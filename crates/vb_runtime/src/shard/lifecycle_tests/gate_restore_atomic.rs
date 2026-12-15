#[test]
fn recovery_rejects_later_gate_conflict_without_ownership_and_can_retry()
-> Result<(), Box<dyn std::error::Error>> {
    let (mut shard, _, run, artifact, workflow, admission, next, started, attempts, bytes) =
        recovery_gate_shard()?;
    let owner = vb_core::RunId::new(87);
    let existing = recovery_test_open_gate(owner, 8);
    let conflict = existing.gate.id;
    shard.restore_open_gates(owner, &[existing])?;
    let command = recovery_gate_command(
        run,
        artifact,
        workflow,
        admission,
        next,
        started,
        attempts,
        bytes,
        RecoveredRunBoundary::none(),
        vec![
            recovery_test_open_gate(run, 7),
            recovery_test_open_gate(run, 8),
        ],
    )?;
    let prior = vb_storage::EventSeq::new(71);
    shard.seed_journal_sequence(run, prior)?;
    let before = shard.usage_snapshot();
    let result = shard.handle_recover(command.clone());
    if result != Err(crate::RuntimeError::GateAlreadyOpen { gate: conflict }) {
        return Err(format!("expected conflict on second gate, got {result:?}").into());
    }
    if shard.open_gate_count(run) != 0
        || shard.open_gate_for(owner) != Some(conflict)
        || shard.run_state_contains(run)
        || shard.runtime_state_get(run).is_some()
        || shard.journal_seq_get(run) != Some(prior)
        || shard.aggregate_reservation(run).is_some()
        || shard.usage_snapshot() != before
        || shard.global_cost_usage() != 0
    {
        return Err("failed gate recovery changed ownership, accounting or journal cursor".into());
    }
    shard.retire_run_gates(owner);
    shard.handle_recover(command)?;
    if shard.open_gate_count(run) != 2
        || shard.runtime_state_get(run) != Some(crate::shard::types::RuntimeState::Resumable)
        || shard.journal_seq_get(run) != Some(next)
        || shard.aggregate_reservation(run).is_none()
        || shard.pending_action_get(run).is_some()
    {
        return Err("gate retry did not publish exactly one suspended owner".into());
    }
    Ok(())
}

#[test]
fn gate_batch_rejects_duplicate_id_and_capacity_without_inserting_first_gate()
-> Result<(), Box<dyn std::error::Error>> {
    let run = vb_core::RunId::new(6243);
    let mut shard = crate::shard::Shard::new(crate::shard::ShardConfig {
        max_open_gates: 2,
        ..small_config()
    })?;
    let gate = |id| recovery_test_open_gate(run, id);
    let duplicate = shard.restore_open_gates(run, &[gate(7), gate(7)]);
    if duplicate
        != Err(crate::RuntimeError::GateAlreadyOpen {
            gate: gate(7).gate.id,
        })
        || shard.open_gate_count(run) != 0
    {
        return Err(format!("duplicate gate was not rejected atomically: {duplicate:?}").into());
    }
    let over = shard.restore_open_gates(run, &[gate(7), gate(8), gate(9)]);
    if over != Err(crate::RuntimeError::OpenGateCapacityExceeded { capacity: 2 })
        || shard.open_gate_count(run) != 0
    {
        return Err(format!("gate capacity check was not atomic: {over:?}").into());
    }
    shard.restore_open_gates(run, &[gate(7), gate(8)])?;
    if shard.open_gate_count(run) != 2 {
        return Err("gate batch at exact capacity did not publish both gates".into());
    }
    Ok(())
}
