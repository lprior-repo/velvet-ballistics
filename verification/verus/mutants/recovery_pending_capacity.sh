# Run inside the mutation gate's isolated copy with both helpers available.
kernel_mutant recovery_pending_capacity vb_runtime/src/runtime/recovery_product/attempts/recovery_pending_capacity.rs \
    'maximum == capacity' 'maximum >= capacity' 'accept a smaller inline ticket'
kernel_mutant recovery_pending_capacity vb_runtime/src/runtime/recovery_product/attempts/recovery_pending_capacity.rs \
    'capacity != 0 && matches!(u16::try_from(value), Ok(n) if n == capacity)' 'matches!(u16::try_from(value), Ok(n) if n == capacity)' 'accept a zero slot'
kernel_mutant recovery_pending_capacity vb_runtime/src/runtime/recovery_product/attempts/recovery_pending_capacity.rs \
    'matches!(u16::try_from(value), Ok(n) if n == capacity)' 'value as u16 == capacity' 'narrow an oversized signed retry slot'
kernel_mutant recovery_pending_capacity vb_runtime/src/runtime/recovery_product/attempts/recovery_pending_capacity.rs \
    '        Source::Default => 1 == capacity,' '        Source::Default => capacity <= 1,' 'accept zero without a policy'
caller_mutant vb_runtime/src/runtime/recovery_product/attempts.rs \
    'permits(ticket.capacity, source)' 'permits(ticket.attempt, source)' validate_pending_action_capacity 'compare against the current attempt'
caller_mutant vb_runtime/src/runtime/recovery_product/attempts.rs \
    'return Ok(Source::Inline(policy.max_attempts));' 'return Ok(Source::Default);' capacity_source 'ignore inline retry policy'
caller_mutant vb_runtime/src/runtime/recovery_product/attempts.rs \
    'Some(value) => Source::Slot(value),' 'Some(value) => Source::Default,' capacity_source 'ignore the frame value'
caller_mutant vb_runtime/src/runtime/recovery_product/attempts.rs \
    '.read_slot(*policy_slot)' '.read_slot(vb_core::SlotIdx::new(0))' retry_policy_value 'always read the first slot'
caller_mutant vb_runtime/src/runtime/recovery_product.rs \
    'evidence.complete_frame.as_ref(),' 'None,' recovered_boundary 'discard recovered frame at the resume boundary'
