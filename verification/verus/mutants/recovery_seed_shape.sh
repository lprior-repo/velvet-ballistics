# Recovered frame shape: run with the production mutation helpers in an isolated copy.
kernel_mutant recovery_seed_shape vb_runtime/src/recovery/frame/seed_shape.rs \
    'steps != 0 && first < steps && pc < steps' 'steps != 0 && first < steps && pc <= steps' 'accept one-past-end PC'
kernel_mutant recovery_seed_shape vb_runtime/src/recovery/frame/seed_shape.rs \
    '    step_rows <= steps && slot_rows <= slots && pending <= steps' '    step_rows <= steps && slot_rows <= slots && pending <= slots' 'cap pending actions by slots'
kernel_mutant recovery_seed_shape vb_runtime/src/recovery/frame/seed_shape.rs \
    '    key < extent' '    key <= extent' 'accept index equal to extent'
kernel_mutant recovery_seed_shape vb_runtime/src/recovery/frame/seed_shape.rs \
    '    left == right' '    left != right' 'invert duplicate key detection'
caller_mutant vb_runtime/src/recovery/frame.rs \
    'seed.first_step.as_usize(), seed.pc.as_usize()' 'seed.first_step.as_usize(), seed.first_step.as_usize()' validate_seed_dimensions 'ignore PC'
caller_mutant vb_runtime/src/recovery/frame.rs \
    '        seed.pending_actions.len(),' '        seed.steps.len(),' validate_seed_entry_caps 'ignore pending action count'
caller_mutant vb_runtime/src/recovery/frame.rs \
    'validate_recovered_step_entries(&seed.steps, step_count)?;' 'validate_recovered_step_entries(&seed.steps, slot_count)?;' validate_recovery_seed_shape 'check steps against slots'
caller_mutant vb_runtime/src/recovery/frame.rs \
    'seed_shape::in_range(entry.slot.as_usize(), slot_count)' 'seed_shape::in_range(0, slot_count)' validate_recovered_slot_entries 'discard slot key'
caller_mutant vb_runtime/src/recovery/frame.rs \
    'if rest.iter().any(|candidate| same_key(first, candidate))' 'if rest.first().is_some_and(|candidate| same_key(first, candidate))' has_duplicate_by 'only compare adjacent keys'
caller_mutant vb_runtime/src/recovery/frame.rs \
    'entries: &[RecoveredStepEntry],
    step_count: usize,
) -> RuntimeResult<()> {
    if entries' 'entries: &[RecoveredStepEntry],
    step_count: usize,
) -> RuntimeResult<()> {
    if false && entries' validate_recovered_step_entries 'skip step bounds'
caller_mutant vb_runtime/src/recovery/frame.rs \
    'entries: &[RecoveredPendingAction],
    step_count: usize,
) -> RuntimeResult<()> {
    if entries' 'entries: &[RecoveredPendingAction],
    step_count: usize,
) -> RuntimeResult<()> {
    if false && entries' validate_pending_action_entries 'skip pending bounds'
