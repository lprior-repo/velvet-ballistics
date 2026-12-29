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
        assert_eq!(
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
        assert_eq!(server.runtime.occupancy().runs, 1);
        assert!(
            server
                .runtime
                .lookup_pending_action_ticket(RUN, 0)
                .is_some()
        );
        assert!(
            !server
                .runtime
                .shard_for_test(RUN)?
                .terminal_runs_contains(RUN)
        );
        Ok(())
    })
}

fn assert_terminal_retry_state(server: &mut Server, rows: &[JournalEvent]) -> Check {
    assert_eq!(server.db.events_for_run_full(RUN)?, rows);
    assert_eq!(server.runtime.occupancy(), Default::default());
    assert_eq!(server.runtime.global_cost_usage(), 0);
    assert!(
        server
            .runtime
            .shard_for_test(RUN)?
            .terminal_runs_contains(RUN)
    );
    assert_eq!(server.runtime.cancel_run_from_ipc(RUN), Ok(()));
    assert_eq!(server.runtime.lookup_pending_action_ticket(RUN, 0), None);
    Ok(())
}
