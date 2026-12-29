type StaleRunFixture = (
    Shard,
    std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    ActionTicket,
    ActionTicket,
);

fn stale_run_fixture() -> Result<StaleRunFixture, proptest::test_runner::TestCaseError> {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("stale-run shard setup: {error:?}"))
    })?;
    if let Some(catalog) = shard.artifact_store.executor_catalog() {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "unexpected executor catalog for stale-run fixture: {catalog:?}"
        )));
    }
    let run = RunId::new(61_201);
    let workflow = require_workflow("stale-run suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let old = shard
        .pending_action_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing initial ticket"))?;
    proptest::prop_assert_eq!(old.run_attempt, 1);
    proptest::prop_assert_eq!(old.attempt, 1);
    proptest::prop_assert_ne!(old.seq, SeqNo::new(1));
    proptest::prop_assert_ne!(old.capacity, 2);
    proptest::prop_assert_ne!(old.fencing_token, 0);
    proptest::prop_assert!(vb_core::action::action_ticket_has_valid_key(old));
    let current = rekey_run_ticket(old, 2);
    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing live run"))?;
    state.run_attempt = core::num::NonZeroU16::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid run attempt"))?;
    proptest::prop_assert_eq!(state.action_attempts.first().copied(), Some(1));
    proptest::prop_assert_eq!(shard.pending_action_insert(run, current), Ok(Some(old)));
    proptest::prop_assert_eq!(shard.require_pending_action_ownership(current), Ok(()));
    Ok((shard, journal, old, current))
}

fn rekey_run_ticket(mut ticket: ActionTicket, run_attempt: u16) -> ActionTicket {
    ticket.run_attempt = run_attempt;
    ticket.idempotency_key = vb_core::action::compute_action_idempotency_key(
        ticket.run,
        ticket.run_attempt,
        ticket.seq,
        ticket.action,
    );
    ticket
}

fn assert_completion_rejected_without_effects(
    shard: &mut Shard,
    journal: &crate::journal::VolatileRuntimeJournal,
    live: RunId,
    incoming: ActionTicket,
    expected: RuntimeError,
) -> proptest::test_runner::TestCaseResult {
    assert_stale_route_rejected_without_effects(shard, journal, live, expected, |shard| {
        let output = ActionOutputReady {
            output_slot: SlotIdx::ZERO,
            value: SlotValue::I64(7),
            taint: Taint::Clean,
            encoded_len: 2,
        };
        shard.handle_action_completion(incoming, output)
    })
}

fn assert_stale_route_rejected_without_effects(
    shard: &mut Shard,
    journal: &crate::journal::VolatileRuntimeJournal,
    live: RunId,
    expected: RuntimeError,
    operation: impl FnOnce(&mut Shard) -> crate::RuntimeResult<()>,
) -> proptest::test_runner::TestCaseResult {
    let state = shard
        .run_state_get(live)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing before state"))?;
    let frame = state.frame.clone();
    let store = state.store.clone();
    let attempts = state.action_attempts.clone();
    let run_attempt = state.run_attempt;
    let pending = shard.pending_action_clone();
    let counters = shard.counters().snapshot();
    let events = require_snapshot(journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    let sequences = shard.journal_sequences.clone();
    let trace = shard
        .trace_ring()
        .snapshot_for_run(live, shard.trace_ring().capacity());
    let active = shard.active_run_count();
    let reservation = shard.aggregate_reservation(live);
    let global = shard.global_cost_usage();
    proptest::prop_assert!(reservation.is_some());
    proptest::prop_assert_eq!(operation(shard), Err(expected));
    proptest::prop_assert_eq!(shard.aggregate_reservation(live), reservation);
    proptest::prop_assert_eq!(shard.global_cost_usage(), global);
    let after = shard
        .run_state_get(live)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing after state"))?;
    proptest::prop_assert_eq!(&after.frame, &frame);
    proptest::prop_assert_eq!(&after.store, &store);
    proptest::prop_assert_eq!(&after.action_attempts, &attempts);
    proptest::prop_assert_eq!(after.run_attempt, run_attempt);
    proptest::prop_assert_eq!(shard.pending_action_clone(), pending);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(
        require_snapshot(journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        events
    );
    proptest::prop_assert_eq!(&shard.journal_sequences, &sequences);
    proptest::prop_assert_eq!(
        shard
            .trace_ring()
            .snapshot_for_run(live, shard.trace_ring().capacity()),
        trace
    );
    proptest::prop_assert_eq!(shard.active_run_count(), active);
    Ok(())
}

#[test]
fn ticket_authority_replays_tlc_deliveries() -> Result<(), Box<dyn std::error::Error>> {
    let rows = include_str!("../../../tests/fixtures/ticket_authority.txt");
    let mut seen = std::collections::BTreeSet::new();
    for present in ["0", "1"] {
        let (mut shard, journal, _, initial) = stale_run_fixture().map_err(|e| e.to_string())?;
        let current = ActionTicket {
            capacity: 3,
            attempt: 3,
            fencing_token: shard.fencing_tokens.mint(initial.run),
            ..initial
        };
        let run = current.run;
        shard
            .run_state_get_mut(run)
            .ok_or("missing live state")?
            .action_attempts[0] = 3;
        check_assert_eq!(shard.pending_action_remove(run), Some(initial));
        if present == "1" {
            check_assert_eq!(shard.pending_action_insert(run, current)?, None);
        }
        for row in rows.lines().filter(|line| line.starts_with(present)) {
            let [live, variation, epoch, attempt, fence, decision]: [&str; 6] = row
                .split('|')
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| row)?;
            check_assert_eq!(live, present);
            check_condition!(seen.insert((live, variation, epoch, attempt, fence)));
            let mut incoming = rekey_run_ticket(current, epoch.parse()?);
            incoming.attempt = attempt.parse()?;
            incoming.fencing_token = match fence {
                "0" => 0,
                "1" => initial.fencing_token,
                "2" => current.fencing_token,
                _ => return Err(row.into()),
            };
            match variation {
                "Exact" => {}
                "BadKey" => incoming.idempotency_key ^= 1,
                "OtherStep" => incoming.step = StepIdx::new(1),
                "WrongCapacity" => incoming.capacity = 4,
                "AbsentRun" => incoming.run = RunId::new(run.get() + 1),
                _ => return Err(row.into()),
            }
            let expected = match decision {
                "Owned" => {
                    check_assert_eq!(
                        shard.require_pending_action_ownership(incoming),
                        Ok(()),
                        "{row}"
                    );
                    continue;
                }
                "StaleRun" => RuntimeError::StaleAttempt {
                    incoming: incoming.run_attempt,
                    current: current.run_attempt,
                },
                "StaleAction" => RuntimeError::StaleAttempt {
                    incoming: incoming.attempt,
                    current: current.attempt,
                },
                "StaleFence" => RuntimeError::StaleFencingToken {
                    incoming: incoming.fencing_token,
                },
                "Invalid" => RuntimeError::InvalidActionCompletion,
                "RunNotFound" => RuntimeError::RunNotFound,
                _ => return Err(row.into()),
            };
            assert_completion_rejected_without_effects(
                &mut shard, &journal, run, incoming, expected,
            )
            .map_err(|error| format!("{row}: {error}"))?;
        }
    }
    check_assert_eq!(seen.len(), 600);
    check_assert_eq!(rows.lines().count(), seen.len());
    Ok(())
}

#[test]
fn previous_run_attempt_same_action_attempt_has_exact_stale_diagnostic()
-> proptest::test_runner::TestCaseResult {
    let (mut shard, journal, old, current) = stale_run_fixture()?;
    proptest::prop_assert_eq!(current.run_attempt, 2);
    proptest::prop_assert_eq!(current.attempt, old.attempt);
    proptest::prop_assert_ne!(old.idempotency_key, current.idempotency_key);
    assert_completion_rejected_without_effects(
        &mut shard,
        &journal,
        current.run,
        old,
        RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2,
        },
    )
}

#[test]
fn prior_run_diagnostic_does_not_replace_identity_or_future_rejections()
-> proptest::test_runner::TestCaseResult {
    for case in 0..11 {
        let (mut shard, journal, old, current) = stale_run_fixture()?;
        let mut incoming = old;
        let expected = match case {
            0 => {
                incoming.idempotency_key ^= 1;
                RuntimeError::InvalidActionCompletion
            }
            1 => {
                incoming.step = StepIdx::new(1);
                RuntimeError::InvalidActionCompletion
            }
            2 => {
                incoming.action = ActionId::new(1);
                incoming = rekey_run_ticket(incoming, 1);
                RuntimeError::InvalidActionCompletion
            }
            3 => {
                incoming.seq = SeqNo::new(1);
                incoming = rekey_run_ticket(incoming, 1);
                RuntimeError::InvalidActionCompletion
            }
            4 => {
                incoming.capacity = 2;
                RuntimeError::InvalidActionCompletion
            }
            5 => {
                incoming = rekey_run_ticket(incoming, 3);
                RuntimeError::InvalidActionCompletion
            }
            6 => {
                incoming = rekey_run_ticket(incoming, 0);
                RuntimeError::InvalidActionCompletion
            }
            7 => {
                incoming.attempt = 0;
                RuntimeError::InvalidActionCompletion
            }
            8 => {
                incoming.attempt = 2;
                RuntimeError::InvalidActionCompletion
            }
            9 => {
                incoming.run = RunId::new(61_202);
                incoming = rekey_run_ticket(incoming, 1);
                RuntimeError::RunNotFound
            }
            _ => {
                let state = shard
                    .run_state_get_mut(current.run)
                    .ok_or("missing live state")
                    .map_err(proptest::test_runner::TestCaseError::fail)?;
                state.run_attempt = core::num::NonZeroU16::new(3)
                    .ok_or("invalid attempt")
                    .map_err(proptest::test_runner::TestCaseError::fail)?;
                RuntimeError::InvalidActionCompletion
            }
        };
        assert_completion_rejected_without_effects(
            &mut shard,
            &journal,
            current.run,
            incoming,
            expected,
        )?;
    }
    Ok(())
}

#[test]
fn current_invocation_fencing_and_old_action_attempt_controls_remain_distinct()
-> proptest::test_runner::TestCaseResult {
    let (mut shard, journal, _, current) = stale_run_fixture()?;
    let token = shard.fencing_tokens.mint(current.run);
    proptest::prop_assert_ne!(token, current.fencing_token);
    assert_completion_rejected_without_effects(
        &mut shard,
        &journal,
        current.run,
        current,
        RuntimeError::StaleFencingToken {
            incoming: current.fencing_token,
        },
    )?;
    let unknown_token = ActionTicket {
        fencing_token: 0,
        ..current
    };
    proptest::prop_assert_eq!(
        shard.require_pending_action_ownership(unknown_token),
        Ok(())
    );
    let newest = ActionTicket {
        fencing_token: token,
        ..current
    };
    proptest::prop_assert_eq!(shard.require_pending_action_ownership(newest), Ok(()));

    let (mut shard, journal, _, current) = stale_run_fixture()?;
    let pending = ActionTicket {
        attempt: 2,
        capacity: 2,
        ..current
    };
    let state = shard
        .run_state_get_mut(current.run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing live state"))?;
    *state
        .action_attempts
        .first_mut()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing action attempt"))? = 2;
    proptest::prop_assert_eq!(
        shard.pending_action_insert(current.run, pending),
        Ok(Some(current))
    );
    let previous_action = ActionTicket {
        attempt: 1,
        ..pending
    };
    assert_completion_rejected_without_effects(
        &mut shard,
        &journal,
        current.run,
        previous_action,
        RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2,
        },
    )?;
    proptest::prop_assert_eq!(shard.pending_action_remove(current.run), Some(pending));
    assert_completion_rejected_without_effects(
        &mut shard,
        &journal,
        current.run,
        pending,
        RuntimeError::InvalidActionCompletion,
    )
}

#[test]
fn previous_run_attempt_failure_rejects_before_effects() -> proptest::test_runner::TestCaseResult {
    let (mut shard, journal, old, current) = stale_run_fixture()?;
    assert_stale_route_rejected_without_effects(
        &mut shard,
        &journal,
        current.run,
        RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2,
        },
        |shard| {
            shard.handle_action_failure(
                old,
                ActionFailure {
                    code: ActionFailureCode::Rejected,
                    retry_policy: VbRetryPolicy::NonRetryable,
                    taint: Taint::Clean,
                    detail: None,
                    encoded_len: 0,
                },
            )
        },
    )
}

#[test]
fn previous_run_attempt_registered_context_rejects_before_artifact_lookup()
-> proptest::test_runner::TestCaseResult {
    let (mut shard, journal, old, current) = stale_run_fixture()?;
    assert_stale_route_rejected_without_effects(
        &mut shard,
        &journal,
        current.run,
        RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2,
        },
        |shard| shard.registered_action_context(old).map(|_| ()),
    )
}

#[test]
fn canonical_zero_and_future_run_attempts_remain_invalid() -> proptest::test_runner::TestCaseResult
{
    let (shard, _journal, _old, current) = stale_run_fixture()?;
    proptest::prop_assert_eq!(current.run_attempt, 2);
    proptest::prop_assert_eq!(shard.require_pending_action_ownership(current), Ok(()));

    for run_attempt in [0, 3, u16::MAX] {
        let incoming = rekey_run_ticket(current, run_attempt);
        proptest::prop_assert!(vb_core::action::action_ticket_has_valid_key(incoming));
        proptest::prop_assert_eq!(incoming.run_attempt, run_attempt);
        proptest::prop_assert_eq!(incoming.run, current.run);
        proptest::prop_assert_eq!(incoming.step, current.step);
        proptest::prop_assert_eq!(incoming.seq, current.seq);
        proptest::prop_assert_eq!(incoming.action, current.action);
        proptest::prop_assert_eq!(incoming.attempt, current.attempt);
        proptest::prop_assert_eq!(incoming.capacity, current.capacity);
        proptest::prop_assert_eq!(incoming.fencing_token, current.fencing_token);
        proptest::prop_assert_eq!(
            shard.require_pending_action_ownership(incoming),
            Err(RuntimeError::InvalidActionCompletion),
        );
    }
    proptest::prop_assert_eq!(shard.require_pending_action_ownership(current), Ok(()));
    Ok(())
}
