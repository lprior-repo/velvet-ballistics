use crate::journal::VolatileRuntimeJournal;
use std::sync::Arc;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Row = [&'static str; 12];

fn recover_command_fixture(
    gates: Vec<crate::shard::types::OpenGate>,
) -> Check<(Shard, RecoverRunCommand, Arc<VolatileRuntimeJournal>, RunId)> {
    let (source, _, run, artifact, workflow, admission, next, started, attempts, bytes) =
        recovery_gate_shard().map_err(|error| error.to_string())?;
    let store = source.artifact_store.clone();
    let command = recovery_gate_command(
        GateRecoveryState {
            run_id: run,
            artifact_digest: artifact,
            workflow_digest: workflow,
            admission,
            next_seq: next,
            started_millis: started,
            action_attempts: attempts,
            journal_bytes: bytes,
        },
        RecoveredRunBoundary::none(),
        gates,
    )?;
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut config = small_config();
    config.max_active_runs = 16;
    let shard = Shard::new_with_journal_and_artifact_store(config, journal.clone(), store)?;
    Ok((shard, command, journal, run))
}

fn assert_recover_model_row(
    shard: &Shard,
    journal: &VolatileRuntimeJournal,
    command: &RecoverRunCommand,
    run: RunId,
    prior: vb_storage::EventSeq,
    row: Row,
) -> Check {
    check_assert_eq!(
        row[4].parse::<usize>()?,
        shard.command_queue_len(),
        "{row:?}"
    );
    check_assert_eq!(
        row[5] == "Recovered",
        shard.run_state_contains(run),
        "{row:?}"
    );
    check_assert_eq!(
        row[6] == "Y",
        shard.checked_out_run_contains(run),
        "{row:?}"
    );
    match row[7] {
        "Prior" => check_assert_eq!(shard.journal_seq_get(run), Some(prior), "{row:?}"),
        "Next" => check_assert_eq!(
            shard.journal_seq_get(run),
            Some(command.next_seq),
            "{row:?}"
        ),
        "Next+2" => check_assert_eq!(
            shard.journal_seq_get(run).map(vb_storage::EventSeq::get),
            command.next_seq.get().checked_add(2),
            "{row:?}"
        ),
        "None" => check_assert_eq!(shard.journal_seq_get(run), None, "{row:?}"),
        other => return Err(format!("unknown sequence state {other}").into()),
    }
    let crate::shard::types::RecoveredAdmissionKind::Historical(admission) = &command.admission
    else {
        return Err("missing historical admission".into());
    };
    let requested = admission.budget().ok_or("missing budget")?;
    check_assert_eq!(
        shard.aggregate_reservation(run),
        (row[8] == "Active").then_some(vb_core::AggregateReservation { run, requested }),
        "{row:?}"
    );
    check_assert_eq!(
        shard.global_cost_usage(),
        if row[8] == "Empty" {
            0
        } else {
            requested.max_cost_units
        },
        "{row:?}"
    );
    let events = journal.snapshot()?;
    let pending = shard.pending_action_get(run);
    match (row[9], events.as_slice()) {
        ("Empty", []) => check_assert_eq!(pending, None),
        (
            "StepStarted,ActionScheduledTicket",
            [
                RuntimeJournalEvent::StepStarted {
                    run: owner,
                    step: StepIdx::ZERO,
                    attempt: 1,
                },
                RuntimeJournalEvent::ActionScheduledTicket {
                    ticket,
                    input: SlotIdx::ZERO,
                    output,
                    action_abi_digest,
                },
            ],
        ) => {
            check_assert_eq!(*owner, run);
            check_assert_eq!(
                (ticket.run, ticket.step, ticket.action, ticket.attempt),
                (run, StepIdx::ZERO, ActionId::new(0), 1)
            );
            check_assert_eq!(pending, Some(*ticket));
            check_assert_eq!(*output, SlotIdx::new(1));
            check_assert_eq!(
                *action_abi_digest,
                crate::recovery::action_contract_abi_digest(&action_recovery_test_contract()?)?
            );
        }
        _ => return Err(format!("{row:?}: {events:?}").into()),
    }
    check_assert_eq!(
        shard.open_gate_for(RunId::new(87)),
        (row[10] == "Y").then_some(vb_core::manual_gate::GateId::new(8))
    );
    check_assert_eq!(
        shard.open_gate_count(run),
        if row[7] == "Next" { 2 } else { 0 }
    );
    for other in 100..116 {
        check_assert_eq!(
            shard.journal_seq_get(RunId::new(other)),
            (row[11] == "Y").then_some(prior)
        );
    }
    Ok(())
}

fn replay_recover_command_rows(
    scenario: &str,
    mut shard: Shard,
    mut command: RecoverRunCommand,
    journal: Arc<VolatileRuntimeJournal>,
    run: RunId,
    rows: &[Row],
) -> Check {
    let prior = vb_storage::EventSeq::new(71);
    if scenario != "Duplicate" && scenario != "SequenceRetry" {
        shard.seed_journal_sequence(run, prior)?;
    }
    if scenario == "SequenceRetry" {
        for other in 100..116 {
            shard.seed_journal_sequence(RunId::new(other), prior)?;
        }
    }
    if scenario == "Duplicate" {
        shard.handle_recover(command.clone())?;
    }
    if scenario == "CheckedOut" {
        shard.checked_out_run_insert(run)?;
    }
    if scenario == "Authority" {
        command.workflow_digest = WorkflowDigest::from_bytes([251; 32]);
    }
    if scenario == "GateRetry" {
        shard.restore_open_gates(
            RunId::new(87),
            &[recovery_test_open_gate(RunId::new(87), 8).map_err(|e| e.to_string())?],
        )?;
    }
    check_assert_eq!(shard.command_queue_len(), 0);
    check_assert_eq!(shard.run_state_contains(run), scenario == "Duplicate");
    check_assert_eq!(
        shard.checked_out_run_contains(run),
        scenario == "CheckedOut"
    );
    check_assert_eq!(
        shard.journal_seq_get(run),
        match scenario {
            "Duplicate" => Some(vb_storage::EventSeq::new(command.next_seq.get() + 2)),
            "SequenceRetry" => None,
            _ => Some(prior),
        }
    );
    check_assert_eq!(
        shard.aggregate_reservation(run).is_some(),
        scenario == "Duplicate"
    );
    check_assert_eq!(!journal.snapshot()?.is_empty(), scenario == "Duplicate");
    check_assert_eq!(
        shard.open_gate_for(RunId::new(87)).is_some(),
        scenario == "GateRetry"
    );

    for (index, &row) in rows.iter().enumerate() {
        check_assert_eq!(row[1].parse::<usize>()?, index + 1);
        let journal_before = journal.snapshot()?;
        let usage_before = shard.usage_snapshot().aggregate;
        match (row[2], row[3]) {
            ("Enqueue" | "EnqueueRetry", "Ok") => shard.enqueue(ShardCommand::Recover {
                command: Box::new(command.clone()),
            })?,
            ("ReleaseGate", "Released") => shard.retire_run_gates(RunId::new(87)),
            ("DropSequence", "Freed") => {
                for other in 100..116 {
                    shard.discard_journal_sequence(RunId::new(other));
                }
            }
            ("Dispatch", _) => {
                let result = shard.tick();
                match row[3] {
                    "Recovered" => check_assert_eq!(result, Ok(true), "{row:?}"),
                    "RunAlreadyExists" => {
                        check_assert_eq!(result, Err(RuntimeError::RunAlreadyExists), "{row:?}")
                    }
                    "AuthorityMismatch" => check_condition!(
                        matches!(&result, Err(RuntimeError::Recovery { error }) if error.starts_with("workflow digest mismatch:")),
                        "{row:?}: {result:?}"
                    ),
                    "SequenceFailure" => check_assert_eq!(
                        result,
                        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 16 }),
                        "{row:?}"
                    ),
                    "GateConflict" => check_assert_eq!(
                        result,
                        Err(RuntimeError::GateAlreadyOpen {
                            gate: vb_core::manual_gate::GateId::new(8),
                        }),
                        "{row:?}"
                    ),
                    other => return Err(format!("unknown recover result {other}").into()),
                }
            }
            other => return Err(format!("unknown recover action {other:?}").into()),
        }
        if row[3] != "Recovered" {
            check_assert_eq!(journal.snapshot()?, journal_before, "{row:?}");
            check_assert_eq!(shard.usage_snapshot().aggregate, usage_before, "{row:?}");
        }
        assert_recover_model_row(&shard, &journal, &command, run, prior, row)?;
    }
    Ok(())
}

#[test]
fn recover_command_replays_tlc_outcomes() -> Check {
    let mut rows = Vec::new();
    let mut keys = std::collections::BTreeSet::new();
    for line in include_str!("../../../tests/fixtures/recover_command.txt").lines() {
        let row: Row = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| line)?;
        check_condition!(keys.insert((row[0], row[1])));
        rows.push(row);
    }
    check_assert_eq!(
        rows.iter()
            .map(|row| row[0])
            .collect::<std::collections::BTreeSet<_>>(),
        [
            "Authority",
            "CheckedOut",
            "Duplicate",
            "GateRetry",
            "SequenceRetry",
            "Success"
        ]
        .into_iter()
        .collect()
    );
    check_assert_eq!(rows.len(), 18);
    for scenario in [
        "Authority",
        "CheckedOut",
        "Duplicate",
        "GateRetry",
        "SequenceRetry",
        "Success",
    ] {
        let scenario_rows: Vec<_> = rows
            .iter()
            .copied()
            .filter(|row| row[0] == scenario)
            .collect();
        let gate_ids = if scenario == "GateRetry" {
            vec![
                recovery_test_open_gate(RunId::new(1), 7).map_err(|e| e.to_string())?,
                recovery_test_open_gate(RunId::new(1), 8).map_err(|e| e.to_string())?,
            ]
        } else {
            Vec::new()
        };
        let (shard, command, journal, run) = recover_command_fixture(gate_ids)?;
        replay_recover_command_rows(scenario, shard, command, journal, run, &scenario_rows)?;
    }
    Ok(())
}
