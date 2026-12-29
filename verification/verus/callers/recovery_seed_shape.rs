const CALLS: [&str; 4] = ["seed_shape::dimensions", "seed_shape::within_caps", "seed_shape::in_range", "seed_shape::same_key"];

#[path = "crates/vb_runtime/src/recovery/frame.rs"]
mod frame {
pub(super) fn validate_recovery_seed_shape(seed: &RecoveryFrameSeed) -> RuntimeResult<()> {
    let step_count = usize::from(seed.step_count);
    let slot_count = usize::from(seed.slot_count);
    validate_seed_dimensions(seed, step_count)?;
    validate_seed_entry_caps(seed, step_count, slot_count)?;
    validate_recovered_step_entries(&seed.steps, step_count)?;
    validate_recovered_slot_entries(&seed.slots, slot_count)?;
    validate_pending_action_entries(&seed.pending_actions, step_count)?;
    Ok(())
}

fn validate_seed_dimensions(seed: &RecoveryFrameSeed, step_count: usize) -> RuntimeResult<()> {
    if !seed_shape::dimensions(step_count, seed.first_step.as_usize(), seed.pc.as_usize()) {
        return Err(RuntimeError::InvalidRecoveryHydration);
    }
    Ok(())
}

fn validate_seed_entry_caps(
    seed: &RecoveryFrameSeed,
    step_count: usize,
    slot_count: usize,
) -> RuntimeResult<()> {
    if !seed_shape::within_caps(
        step_count,
        slot_count,
        seed.steps.len(),
        seed.slots.len(),
        seed.pending_actions.len(),
    ) {
        return Err(RuntimeError::InvalidRecoveryHydration);
    }
    Ok(())
}

fn validate_recovered_step_entries(
    entries: &[RecoveredStepEntry],
    step_count: usize,
) -> RuntimeResult<()> {
    if entries
        .iter()
        .any(|entry| !seed_shape::in_range(entry.step.as_usize(), step_count))
        || has_duplicate_by(entries, |left, right| {
            seed_shape::same_key(left.step.as_usize(), right.step.as_usize())
        })
    {
        return Err(RuntimeError::InvalidRecoveryHydration);
    }
    Ok(())
}

fn validate_recovered_slot_entries(
    entries: &[RecoveredSlotEntry],
    slot_count: usize,
) -> RuntimeResult<()> {
    if entries
        .iter()
        .any(|entry| !seed_shape::in_range(entry.slot.as_usize(), slot_count))
        || has_duplicate_by(entries, |left, right| {
            seed_shape::same_key(left.slot.as_usize(), right.slot.as_usize())
        })
    {
        return Err(RuntimeError::InvalidRecoveryHydration);
    }
    Ok(())
}

fn validate_pending_action_entries(
    entries: &[RecoveredPendingAction],
    step_count: usize,
) -> RuntimeResult<()> {
    if entries
        .iter()
        .any(|entry| !seed_shape::in_range(entry.step.as_usize(), step_count))
        || has_duplicate_by(entries, |left, right| {
            seed_shape::same_key(left.step.as_usize(), right.step.as_usize())
        })
    {
        return Err(RuntimeError::InvalidRecoveryHydration);
    }
    Ok(())
}

fn has_duplicate_by<T, F>(entries: &[T], same_key: F) -> bool
where
    F: Fn(&T, &T) -> bool,
{
    let mut remaining = entries;
    while let Some((first, rest)) = remaining.split_first() {
        if rest.iter().any(|candidate| same_key(first, candidate)) {
            return true;
        }
        remaining = rest;
    }
    false
}
}
