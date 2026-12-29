//! A refused first batch rolls back to a live run. Replay the cleanup
//! contract again at the possible ownership boundaries after that rollback.
use super::*;
use crate::journal::{RuntimeJournal, RuntimeJournalEvent as Event};
use crate::shard::{ShardConfig, helpers::make_run_state, lifecycle::tests::finished_workflow};
use std::sync::Arc;
use vb_storage::EventSeq;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(72203);
const OTHER: RunId = RunId::new(72204);
const ROWS: &str = include_str!("../../../../tests/fixtures/owned_drive_failure.txt");

struct RefuseFirstBatch;
impl RuntimeJournal for RefuseFirstBatch {
    fn probe(&self) -> RuntimeResult<()> {
        Ok(())
    }
    fn append(&self, _event: Event) -> RuntimeResult<()> {
        Err(RuntimeError::UnsupportedOperation {
            operation: "expected_batch",
        })
    }
    fn append_sequenced_batch(&self, events: &[Event], seq: EventSeq) -> RuntimeResult<()> {
        check_batch(events, seq).map_err(|error| RuntimeError::Recovery {
            error: error.to_string(),
        })?;
        Err(RuntimeError::JournalFull { capacity: 0 })
    }
}

fn check_batch(events: &[Event], seq: EventSeq) -> Check {
    check_assert_eq!(seq, EventSeq::new(50));
    check_condition!(events.iter().all(|event| event.run_id() == RUN));
    check_condition!(matches!(
        events.first(),
        Some(Event::StepStarted {
            step: vb_core::StepIdx::ZERO,
            ..
        })
    ));
    check_condition!(matches!(events.last(), Some(Event::RunFinished { .. })));
    Ok(())
}

fn failed_drive() -> Check<Shard> {
    let config = ShardConfig {
        command_queue_capacity: 64,
        trace_capacity: 64,
        step_budget_per_tick: 4,
        max_active_runs: 8,
        max_open_gates: 8,
        policy: RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new_with_journal(config, Arc::new(RefuseFirstBatch))?;
    let tenant = Some(vb_core::ids::TenantId::new(94));
    shard.charge_admission_quota(OTHER, tenant, 3)?;
    shard.seed_journal_sequence(OTHER, EventSeq::new(9))?;
    shard.prepare_run_slots(RUN)?;
    shard.charge_admission_quota(RUN, tenant, 5)?;
    let state = make_run_state(finished_workflow().ok_or("workflow")?, RUN).ok_or("state")?;
    check_assert_eq!(
        shard.publish_owned_activation(RUN, state, EventSeq::new(50)),
        Err(RuntimeError::JournalFull { capacity: 0 })
    );
    check_assert_eq!(shard.runtime_state_get(RUN), Some(RuntimeState::Resumable));
    check_assert_eq!(
        shard
            .run_state_get(RUN)
            .ok_or("rollback lost frame")?
            .frame
            .executed(),
        0
    );
    Ok(shard)
}

fn project(shard: &Shard, case: &str, turn: u8) -> Check<String> {
    check_assert_eq!(shard.journal_seq_get(OTHER), Some(EventSeq::new(9)));
    let seq = shard.journal_seq_get(RUN).map_or(0, |s| s.get());
    Ok(format!(
        "{case}|{turn}|{}|{}|{}|{}|{}|{seq}|{}",
        u8::from(shard.run_state_contains(RUN)),
        u8::from(shard.checked_out_run_contains(RUN)),
        u8::from(shard.runtime_state_get(RUN).is_some()),
        u8::from(shard.terminal_runs_contains(RUN)),
        u8::from(shard.owns_run(RUN)),
        shard.global_cost_usage()
    ))
}

// Explicitly move the rolled-back run between owner representations. This
// is separate from the real first drive, which must retain the restored run.
fn transfer(shard: &mut Shard, case: &str) -> Check {
    if case == "live" {
        return Ok(());
    }
    if case != "free" {
        shard.checked_out_run_insert(RUN)?;
    }
    let state = shard.run_state_remove(RUN).ok_or("lost frame")?;
    shard.release_frame(state.frame);
    match case {
        "checked" => shard.runtime_state_terminal_clear(RUN),
        "runtime" => shard.checked_out_run_remove(RUN),
        "terminal" => {
            check_condition!(shard.terminal_runs_insert(RUN)?);
        }
        "free" => (),
        _ => return Err("unknown owner".into()),
    }
    Ok(())
}

#[test]
fn owned_drive_failure_replays_tlc_edges() -> Check {
    let mut rows = Vec::new();
    for case in ["live", "checked", "runtime", "terminal", "free"] {
        let mut shard = failed_drive()?;
        rows.push(project(&shard, case, 0)?);
        transfer(&mut shard, case)?;
        rows.push(project(&shard, case, 1)?);
        for turn in 2..=3 {
            shard.release_unowned_owned_activation_after_drive_failure(RUN)?;
            rows.push(project(&shard, case, turn)?);
        }
    }
    rows.sort();
    check_assert_eq!(rows.join("\n"), ROWS.trim_end());
    Ok(())
}
