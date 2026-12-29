# Source after kernel_mutant and caller_mutant in the isolated mutation driver.
kernel_mutant recovery_completed_tail vb_runtime/src/recovery/full/completed_continuation/recovery_completed_tail.rs \
    'Target::WaitUntil | Target::WaitEvent(true)' 'Target::WaitUntil | Target::WaitEvent(_)' 'continue an untimed event wait'
kernel_mutant recovery_completed_tail vb_runtime/src/recovery/full/completed_continuation/recovery_completed_tail.rs \
    '(Completion::Envelope, Target::Do)' '(Completion::Envelope, Target::Ask)' 'accept an action envelope for an ask'
caller_mutant vb_runtime/src/recovery/full/completed_continuation.rs \
    '!keeps_position(event)' 'keeps_position(event)' completed_tail_step 'select a position-preserving row'
caller_mutant vb_runtime/src/recovery/full/completed_continuation.rs \
    'Target::WaitEvent(matches!(timeout_slot, vb_core::Deadline::Slot(_)))' 'Target::WaitEvent(true)' completed_tail_step 'discard deadline evidence'
