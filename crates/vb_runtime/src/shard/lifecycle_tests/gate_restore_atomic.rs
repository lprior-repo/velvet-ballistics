#[test]
fn recovery_rejects_later_gate_conflict_without_ownership_and_can_retry()
-> proptest::test_runner::TestCaseResult {
    let (mut shard, _, run, artifact, workflow, admission, next, started, attempts, bytes) =
        recovery_gate_shard()?;
    let owner = vb_core::RunId::new(87);
    let existing = recovery_test_open_gate(owner, 8)?;
    let conflict = existing.gate.id;
    shard.restore_open_gates(owner, &[existing])?;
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
        vec![
            recovery_test_open_gate(run, 7)?,
            recovery_test_open_gate(run, 8)?,
        ],
    )
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let prior = vb_storage::EventSeq::new(71);
    shard.seed_journal_sequence(run, prior)?;
    let before = shard.usage_snapshot();
    let result = shard.handle_recover(command.clone());
    if result != Err(crate::RuntimeError::GateAlreadyOpen { gate: conflict }) {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected conflict on second gate, got {result:?}"
        )));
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
        return Err(proptest::test_runner::TestCaseError::fail(
            "failed gate recovery changed ownership, accounting or journal cursor",
        ));
    }
    shard.retire_run_gates(owner);
    shard.handle_recover(command)?;
    if shard.open_gate_count(run) != 2
        || shard.runtime_state_get(run) != Some(crate::shard::types::RuntimeState::Resumable)
        || shard.journal_seq_get(run) != Some(next)
        || shard.aggregate_reservation(run).is_none()
        || shard.pending_action_get(run).is_some()
    {
        return Err(proptest::test_runner::TestCaseError::fail(
            "gate retry did not publish exactly one suspended owner",
        ));
    }
    Ok(())
}

#[test]
fn gate_batch_rejects_duplicate_id_and_capacity_without_inserting_first_gate()
-> proptest::test_runner::TestCaseResult {
    let run = vb_core::RunId::new(6243);
    let mut shard = crate::shard::Shard::new(crate::shard::ShardConfig {
        max_open_gates: 2,
        ..small_config()
    })?;
    let gate = |id| recovery_test_open_gate(run, id);
    let duplicate = shard.restore_open_gates(run, &[gate(7)?, gate(7)?]);
    if duplicate
        != Err(crate::RuntimeError::GateAlreadyOpen {
            gate: gate(7)?.gate.id,
        })
        || shard.open_gate_count(run) != 0
    {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "duplicate gate was not rejected atomically: {duplicate:?}"
        )));
    }
    let over = shard.restore_open_gates(run, &[gate(7)?, gate(8)?, gate(9)?]);
    if over != Err(crate::RuntimeError::OpenGateCapacityExceeded { capacity: 2 })
        || shard.open_gate_count(run) != 0
    {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "gate capacity check was not atomic: {over:?}"
        )));
    }
    shard.restore_open_gates(run, &[gate(7)?, gate(8)?])?;
    if shard.open_gate_count(run) != 2 {
        return Err(proptest::test_runner::TestCaseError::fail(
            "gate batch at exact capacity did not publish both gates",
        ));
    }
    Ok(())
}

#[test]
fn gate_restore_prioritizes_conflict_at_exact_capacity() -> proptest::test_runner::TestCaseResult {
    let run = vb_core::RunId::new(6244);
    let mut shard = crate::shard::Shard::new(crate::shard::ShardConfig {
        max_open_gates: 2,
        ..small_config()
    })?;
    let gate = |id| recovery_test_open_gate(run, id);
    shard.restore_open_gates(run, &[gate(1)?])?;
    let conflict = Err(crate::RuntimeError::GateAlreadyOpen {
        gate: gate(2)?.gate.id,
    });
    proptest::prop_assert_eq!(
        shard.restore_open_gates(run, &[gate(2)?, gate(2)?]),
        conflict
    );
    proptest::prop_assert_eq!(shard.open_gate_count(run), 1);
    shard.restore_open_gates(run, &[gate(2)?])?;
    proptest::prop_assert_eq!(
        shard.restore_open_gates(run, &[gate(1)?]),
        Err(crate::RuntimeError::GateAlreadyOpen {
            gate: gate(1)?.gate.id
        })
    );
    proptest::prop_assert_eq!(
        shard.restore_open_gates(run, &[gate(3)?]),
        Err(crate::RuntimeError::OpenGateCapacityExceeded { capacity: 2 })
    );
    proptest::prop_assert_eq!(shard.open_gate_count(run), 2);
    Ok(())
}
