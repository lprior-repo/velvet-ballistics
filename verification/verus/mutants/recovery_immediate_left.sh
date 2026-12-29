# Source after the isolated gate defines both mutation helpers.
kernel_mutant recovery_immediate_left vb_runtime/src/runtime/recovery_product/immediate_retry/input_scope.rs \
    'if delay != 0 || action != Some(failed) {' 'if delay != 0 {' 'foreign action borrows an immediate retry'
kernel_mutant recovery_immediate_left vb_runtime/src/runtime/recovery_product/immediate_retry/input_scope.rs \
    'else if capacity != limit {' 'else if advances && capacity != limit {' 'exhaustion hides a capacity mismatch'
caller_mutant vb_runtime/src/runtime/recovery_product/immediate_retry.rs \
    'can_advance(ticket.attempt, limit)' 'can_advance(ticket.capacity, limit)' remaining_immediate_retry 'read capacity as attempt'
