// Unlike a stale automatic recovery, an operator retry must pass admission and
// may only discover the refusal when the recovered action schedules its ticket.
#[test]
fn refused_retry_keeps_terminal_until_a_durable_retry_succeeds() -> Check {
    let mut server = first_attempt(50)?;
    let (at, wall) = server.clock;
    with_test_time(at, Some(wall), || -> Check {
        let ticket = server
            .runtime
            .lookup_pending_action_ticket(RUN, 0)
            .ok_or("ticket")?;
        server.runtime.fail_action(
            ticket,
            ActionFailure {
                code: ActionFailureCode::Rejected,
                retry_policy: vb_core::action::RetryPolicy::NonRetryable,
                taint: Taint::Clean,
                detail: None,
                encoded_len: 0,
            },
        )?;
        server.runtime.tick_all()?;
        let rows = server.db.events_for_run_full(RUN)?;
        let Some(JournalEvent::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
            return Err("no durable retry checkpoint".into());
        };
        let next = vb_storage::EventSeq::new(seq.get().checked_add(1).ok_or("overflow")?);
        let retry = || crate::run_checkpoint::decode_checkpoint_payload(payload);
        assert_terminal_retry_state(&mut server, &rows)?;
        server.runtime.recover_retry(RUN, retry()?, next)?;
        // BatchPort implements first-attempt writes only. The default attempt
        // port must refuse attempt two rather than persist it as attempt one.
        check_assert_eq!(
            server.runtime.tick_all(),
            Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_journal_attempt_append",
            })
        );
        assert_terminal_retry_state(&mut server, &rows)?;
        server.runtime.shard_for_test(RUN)?.journal =
            StorageRuntimeJournal::shared_strict(server.db.clone());
        server.runtime.recover_retry(RUN, retry()?, next)?;
        server.runtime.tick_all()?;
        check_assert_eq!(server.runtime.occupancy().runs, 1);
        check_condition!(
            server
                .runtime
                .lookup_pending_action_ticket(RUN, 0)
                .is_some()
        );
        check_condition!(
            !server
                .runtime
                .shard_for_test(RUN)?
                .terminal_runs_contains(RUN)
        );
        Ok(())
    })
}

fn assert_terminal_retry_state(server: &mut Server, rows: &[JournalEvent]) -> Check {
    check_assert_eq!(server.db.events_for_run_full(RUN)?, rows);
    check_assert_eq!(server.runtime.occupancy(), Default::default());
    check_assert_eq!(server.runtime.global_cost_usage(), 0);
    check_condition!(
        server
            .runtime
            .shard_for_test(RUN)?
            .terminal_runs_contains(RUN)
    );
    check_assert_eq!(server.runtime.cancel_run_from_ipc(RUN), Ok(()));
    check_assert_eq!(server.runtime.lookup_pending_action_ticket(RUN, 0), None);
    Ok(())
}

mod terminal_rollback {
    use super::*;
    include!("terminal_rollback.rs");
}

#[test]
fn refused_retry_preserves_terminal_fifo_eviction() -> Check {
    let mut server = first_attempt(50)?;
    let (at, wall) = server.clock;
    with_test_time(at, Some(wall), || -> Check {
        let runtime = &mut server.runtime;
        check_assert_eq!(runtime_config().max_active_runs, 4);
        let [older, younger, fourth, fifth, sixth] =
            [97_200, 97_202, 97_203, 97_204, 97_205].map(RunId::new);
        // The retried marker is neither the first nor the last in the FIFO.
        for run in [older, RUN, younger, fourth] {
            fail_for_terminal_cache(runtime, run)?;
        }
        let rows = server.db.events_for_run_full(RUN)?;
        let Some(JournalEvent::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
            return Err("missing durable retry checkpoint".into());
        };
        let next = vb_storage::EventSeq::new(seq.get().checked_add(1).ok_or("overflow")?);
        runtime.recover_retry(
            RUN,
            crate::run_checkpoint::decode_checkpoint_payload(payload)?,
            next,
        )?;
        check_assert_eq!(
            runtime.tick_all(),
            Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_journal_attempt_append",
            })
        );
        check_assert_eq!(server.db.events_for_run_full(RUN)?, rows);
        check_assert_eq!(runtime.occupancy(), Default::default());
        // Already-over cancellation is a no-op. An evicted id is unknown.
        for run in [older, RUN, younger, fourth] {
            check_assert_eq!(runtime.cancel_run_from_ipc(run), Ok(()));
        }
        fail_for_terminal_cache(runtime, fifth)?;
        check_assert_eq!(
            runtime.cancel_run_from_ipc(older),
            Err(RuntimeError::RunNotFound)
        );
        check_assert_eq!(runtime.cancel_run_from_ipc(RUN), Ok(()));
        fail_for_terminal_cache(runtime, sixth)?;
        check_assert_eq!(
            runtime.cancel_run_from_ipc(RUN),
            Err(RuntimeError::RunNotFound)
        );
        for run in [younger, fourth, fifth, sixth] {
            check_assert_eq!(runtime.cancel_run_from_ipc(run), Ok(()));
        }
        check_assert_eq!(server.db.events_for_run_full(RUN)?, rows);
        Ok(())
    })
}

fn fail_for_terminal_cache(runtime: &mut Runtime, run: RunId) -> Check {
    if run != RUN {
        runtime.submit_direct_with_inputs_grants_and_contracts(
            run,
            retried_action(50)?,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
            CapabilitySet::empty(),
            Box::from([ActionContract {
                required_capabilities: Box::default(),
                ..action_contract(ACTION, 1, 1)
            }]),
        )?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
    }
    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("missing action ticket")?;
    runtime.fail_action(ticket, ActionFailureCode::Rejected.into())?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    Ok(())
}
