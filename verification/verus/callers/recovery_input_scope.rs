const CALLS: [&str; 3] = ["recovery_input_scope::bound", "recovery_input_scope::current", "recovery_input_scope::marker"];

#[path = "crates/vb_runtime/src/recovery/input_binding.rs"]
mod input_binding {
pub fn admission_is_new_bound(event: &JournalEvent) -> bool {
    let budget = match event {
        JournalEvent::RunAdmissionBudget {
            input_digest,
            policy_pin,
            ..
        } => Some((
            matches!(input_digest, vb_storage::RunInputBinding::Digest(_)),
            matches!(policy_pin, vb_storage::RunPolicyPin::Pinned(_)),
        )),
        _ => None,
    };
    recovery_input_scope::bound(budget)
}

fn current_admission_for_run(
    admissions: &AdmissionRows,
    run: RunId,
) -> RuntimeResult<&JournalEvent> {
    let row = admissions
        .current()
        .map(|event| (event.run_id().get(), event));
    recovery_input_scope::current(row, run.get()).map_err(|error| {
        RuntimeError::RecoveryCannotResume {
            reason: String::from(match error {
                recovery_input_scope::Rejection::Missing => "current_admission_missing_or_invalid",
                recovery_input_scope::Rejection::WrongRun => "admission_run_mismatch",
            }),
        }
    })
}

fn roots_with_taints(
    record: &vb_storage::RunInputsRecord,
    taints: &[Option<Taint>],
) -> RuntimeResult<Vec<(SlotIdx, SlotValue, Taint)>> {
    let mut roots = Vec::new();
    roots
        .try_reserve_exact(record.inputs().len())
        .map_err(|_| invalid("retained input capacity"))?;
    record.inputs().iter().try_for_each(|(slot, value)| {
        let taint = recovery_input_scope::marker(taints, slot.as_usize())
            .ok_or_else(|| invalid("retained input declaration missing"))?;
        roots.push((*slot, *value, taint));
        Ok::<(), RuntimeError>(())
    })?;
    Ok(roots)
}
}
