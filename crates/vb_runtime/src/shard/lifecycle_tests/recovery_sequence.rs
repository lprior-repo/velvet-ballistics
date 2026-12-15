use super::{
    CompiledWorkflow, RecoverRunCommand, RecoveredRunBoundary, RunId, RuntimeError, Shard, SlotIdx,
    SlotValue, VolatileRuntimeJournal, WorkflowDigest, action_recovery_contract_store,
    action_recovery_current_admission, action_recovery_test_contract, crash_lab_minimal_parts,
    current_recovery_header_accounting, honest_digest_workflow, small_config,
};
use vb_core::{AggregateReservation, AggregateResourceCapacity};
use vb_storage::EventSeq;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn fixture(
    run: RunId,
    journal: super::SharedRuntimeJournal,
) -> TestResult<(Shard, RecoverRunCommand, AggregateReservation)> {
    let parts = crash_lab_minimal_parts(WorkflowDigest::from_bytes([0; 32]));
    let workflow = honest_digest_workflow(CompiledWorkflow::try_from_parts(parts)?)?;
    let contract = action_recovery_test_contract()?;
    let (digest, store) = action_recovery_contract_store(&workflow, &contract)?;
    let artifact = store.load_accepted_artifact(digest)?;
    let mut config = small_config();
    config.max_active_runs = 1;
    let admission = action_recovery_current_admission(run, &workflow, &artifact, config.policy)?;
    let reservation = AggregateReservation {
        run,
        requested: admission
            .budget()
            .ok_or("missing historical recovery budget")?,
    };
    let origin =
        crate::shard::helpers::wall_clock_millis_since_epoch().ok_or("clock unavailable")?;
    let (next, attempts, bytes) =
        current_recovery_header_accounting(run, &workflow, &admission, origin)?;
    let mut frame = vb_core::RunFrame::new(run, workflow.entry(), 2, 2)?;
    frame.write_slot(SlotIdx::ZERO, SlotValue::I64(0))?;
    let command = RecoverRunCommand::new(
        run,
        frame,
        digest,
        workflow.digest(),
        next,
        crate::primitives::collect::CollectStates::new(),
        RecoveredRunBoundary::none(),
    )
    .with_validated_admission(admission)
    .with_recovered_accounting(Some(origin), Some(attempts), Some(bytes));
    let shard = Shard::new_with_journal_and_artifact_store(config, journal, store)?;
    Ok((shard, command, reservation))
}

fn capacity(max_steps_executable: u64) -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable,
        max_action_tickets: u64::MAX,
        max_parallel_in_flight: u32::MAX,
        max_gather_pages: u64::MAX,
        max_gather_items: u64::MAX,
        max_result_bytes: u64::MAX,
        max_total_slots_written: u64::MAX,
        max_timer_entries: u64::MAX,
        max_trace_events: u64::MAX,
        max_active_runs: u64::MAX,
        max_queue_depth: u64::MAX,
        max_journal_batch_bytes: u64::MAX,
        max_ipc_payload_bytes: u64::MAX,
        max_blob_bytes: u64::MAX,
        max_input_bytes: u64::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

fn check_refusal(
    shard: &mut Shard,
    journal: &VolatileRuntimeJournal,
    command: &RecoverRunCommand,
    prior: Option<EventSeq>,
    resource: &'static str,
    requested: u64,
) -> TestResult {
    let run = command.run;
    let usage = shard.usage_snapshot();
    let result = shard.handle_recover(command.clone());
    let expected = RuntimeError::ResourceQuotaExceeded {
        resource,
        requested,
        available: 0,
    };
    if result.as_ref().err() != Some(&expected) {
        return Err(format!("expected {expected:?}, got {result:?}").into());
    }
    if shard.journal_seq_get(run) != prior
        || shard.run_state_contains(run)
        || shard.aggregate_reservation(run).is_some()
        || shard.usage_snapshot() != usage
        || shard.global_cost_usage() != 0
        || !super::require_snapshot(journal)?.is_empty()
    {
        return Err(format!("failed recovery changed sequence or ownership for {prior:?}").into());
    }
    if prior.is_none() {
        let other = RunId::new(6242);
        shard.seed_journal_sequence(other, EventSeq::ZERO)?;
        shard.discard_journal_sequence(other);
    }
    Ok(())
}

#[test]
fn refused_recovery_preserves_sequence_and_releases_capacity() -> TestResult {
    let run = RunId::new(6241);
    for prior in [None, Some(EventSeq::new(71))] {
        let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
        let (mut shard, command, reservation) = fixture(run, journal.clone())?;
        if let Some(seq) = prior {
            shard.seed_journal_sequence(run, seq)?;
        }
        shard.set_resource_quotas(u64::MAX, 0);
        let steps = u64::from(reservation.requested.max_steps_executable);
        let cost = reservation.requested.max_cost_units;
        check_refusal(
            &mut shard,
            &journal,
            &command,
            prior,
            "global_quota_cost_units",
            cost,
        )?;
        shard.set_resource_quotas(u64::MAX, u64::MAX);
        shard.set_aggregate_capacity(capacity(0))?;
        check_refusal(
            &mut shard,
            &journal,
            &command,
            prior,
            "max_steps_executable",
            steps,
        )?;
        shard.set_aggregate_capacity(capacity(steps))?;
        let next = command.next_seq;
        shard.handle_recover(command)?;
        let usage = shard.usage_snapshot().aggregate;
        if shard.aggregate_reservation(run) != Some(reservation)
            || usage.max_active_runs != 1
            || usage.max_steps_executable != steps
            || usage.max_cost_units != cost
            || shard.global_cost_usage() != cost
        {
            return Err("recovery did not charge the historical reservation exactly once".into());
        }
        let appended = u64::try_from(super::require_snapshot(&journal)?.len())?;
        if shard.pending_action_get(run).is_none()
            || appended == 0
            || shard.journal_seq_get(run).map(EventSeq::get) != next.get().checked_add(appended)
        {
            return Err("accepted recovery failed to advance the restored sequence".into());
        }
    }
    Ok(())
}
