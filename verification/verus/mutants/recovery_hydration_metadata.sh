# Source after kernel_mutant and caller_mutant in the isolated mutation checkout.
kernel_mutant recovery_hydration_metadata vb_storage/src/recovery/hydrate/preconditions/metadata_rules.rs \
    '    actual == expected' '    actual <= expected' 'accept a lower run ID'
kernel_mutant recovery_hydration_metadata vb_storage/src/recovery/hydrate/preconditions/metadata_rules.rs \
    '    row > snapshot' '    row >= snapshot' 'reapply the snapshot row'
kernel_mutant recovery_hydration_metadata vb_storage/src/recovery/hydrate/preconditions/metadata_rules.rs \
    '!(tail_empty && slots_empty && taint_empty)' '!(tail_empty && slots_empty)' 'discard taint-only evidence'
caller_mutant vb_storage/src/recovery/hydrate/preconditions.rs \
    'same_run(snapshot_run.get(), run_id.get())' 'same_run(snapshot_run.get(), snapshot_run.get())' \
    validate_snapshot_metadata 'ignore requested snapshot owner'
caller_mutant vb_storage/src/recovery/hydrate/preconditions.rs \
    'same_run(event.run.get(), run_id.get())' 'same_run(run_id.get(), run_id.get())' \
    validate_tail_run_metadata 'ignore tail owner'
caller_mutant vb_storage/src/recovery/hydrate/preconditions.rs \
    'after_snapshot(event.seq.get(), snapshot_seq.get())' 'after_snapshot(snapshot_seq.get(), event.seq.get())' \
    validate_tail_seq_after_snapshot 'reverse the snapshot cut'
caller_mutant vb_storage/src/recovery/hydrate/preconditions.rs \
    '        snapshot_taint_empty,' '        snapshot_slots_empty,' \
    validate_recovery_data_present 'substitute slots for taint'
