use super::drive_commit_model::{RUN, contracts, plan};
use super::strict_gate_opened_sequence::test_gate;
use super::strict_policy_sequence::test_decision_record;
use super::*;
use crate::runtime::{Runtime, tlc_paths::Check};
use vb_core::manual_gate::ApproverId;
use vb_storage::{FjallJournal, JournalEvent};

fn start(db: &std::sync::Arc<FjallJournal>, stop: &str) -> Check<Runtime> {
    let config = ShardConfig {
        policy: vb_core::RuntimePolicy::Strict,
        step_budget_per_tick: if stop == "continue" { 1 } else { 100 },
        ..ShardConfig::default()
    };
    let mut runtime = Runtime::new(
        std::num::NonZeroUsize::MIN,
        config,
        crate::journal::StorageRuntimeJournal::shared_strict(db.clone()),
    )?;
    let workflow = plan(stop)?;
    let contracts = contracts(&workflow);
    vb_storage::submit_artifact_with_contracts(
        db,
        &workflow,
        vb_core::RuntimePolicy::Strict,
        &contracts,
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        workflow,
        Box::default(),
        CapabilitySet::empty(),
        contracts,
    )?;
    runtime.tick_all()?;
    Ok(runtime)
}

fn set_limit(shard: &mut Shard, total: u64) -> Check {
    let state = shard.run_state_get_mut(RUN).ok_or("missing run")?;
    let admission = state.admission.take().ok_or("missing admission")?;
    let mut budget = admission.budget().ok_or("missing budget")?;
    budget.max_journal_bytes_total = total;
    state.admission = Some(admission.with_attached_budget(budget));
    Ok(())
}

fn written(shard: &Shard) -> Check<u64> {
    Ok(shard
        .run_state_get(RUN)
        .ok_or("missing run")?
        .journal_bytes_written)
}

#[test]
fn legacy_open_strict_byte_boundary() -> Check {
    let dir = tempfile::tempdir()?;
    let db = std::sync::Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = start(&db, "continue")?;
    let shard = runtime.shard_for_test(RUN)?;
    let gate = test_gate(RUN, 7).map_err(|error| error.to_string())?;
    let requester = ApproverId::new("bob".to_owned()).ok_or("requester")?;
    let seq = shard.journal_sequence_for(RUN);
    let row = JournalEvent::GateOpenedEvent {
        run: RUN,
        seq,
        gate: gate.clone(),
        opened_at_ms: 100,
        requester: requester.clone(),
    };
    let mut rows = db.events_for_run_full(RUN)?;
    let before = written(shard)?;
    let exact = before + u64::try_from(postcard::to_allocvec(&row)?.len())?;
    set_limit(shard, exact - 1)?;
    check_assert_eq!(
        shard.open_gate(gate.clone(), 100, requester.clone()),
        Err(RuntimeError::GateJournalBudgetExceeded { gate: gate.id })
    );
    check_assert_eq!(shard.open_gate_for(RUN), None);
    check_assert_eq!(shard.journal_sequence_for(RUN), seq);
    check_assert_eq!(written(shard)?, before);
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    set_limit(shard, exact)?;
    shard.open_gate(gate.clone(), 100, requester)?;
    check_assert_eq!(shard.open_gate_for(RUN), Some(gate.id));
    check_assert_eq!(written(shard)?, exact);
    check_assert_eq!(shard.journal_sequence_for(RUN).get(), seq.get() + 1);
    rows.push(row);
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    Ok(())
}

#[test]
fn policy_strict_byte_boundary() -> Check {
    let dir = tempfile::tempdir()?;
    let db = std::sync::Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = start(&db, "action")?;
    let shard = runtime.shard_for_test(RUN)?;
    let ticket = shard.pending_action_get(RUN).ok_or("missing ticket")?;
    let decision = test_decision_record(ticket);
    let seq = shard.journal_sequence_for(RUN);
    let row = JournalEvent::PolicyDecisionEvent {
        run: RUN,
        seq,
        decision: decision.clone(),
    };
    let mut rows = db.events_for_run_full(RUN)?;
    let before = written(shard)?;
    let exact = before + u64::try_from(postcard::to_allocvec(&row)?.len())?;
    set_limit(shard, exact - 1)?;
    check_assert_eq!(
        shard.append_policy_decision_strict(decision.clone()),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "max_journal_bytes_total",
            requested: exact,
            available: exact - 1
        })
    );
    check_assert_eq!(shard.pending_action_get(RUN), Some(ticket));
    check_assert_eq!(shard.journal_sequence_for(RUN), seq);
    check_assert_eq!(written(shard)?, before);
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    set_limit(shard, exact)?;
    shard.append_policy_decision_strict(decision)?;
    check_assert_eq!(written(shard)?, exact);
    check_assert_eq!(shard.journal_sequence_for(RUN).get(), seq.get() + 1);
    rows.push(row);
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    Ok(())
}
