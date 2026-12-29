# Source after the kernel_mutant and caller_mutant helpers in the isolated copy.
kernel_mutant recovery_pending_layout vb_runtime/src/recovery/full/pending/validate/recovery_pending_layout.rs \
    'i == input && o == output' 'i == input || o == output' 'accept a partially matching action layout'
kernel_mutant recovery_pending_layout vb_runtime/src/recovery/full/pending/validate/recovery_pending_layout.rs \
    '(false, Some((true, true))) => Abi::Match' '(false, Some((true, _))) => Abi::Match' 'accept a different nonzero ABI'
caller_mutant vb_runtime/src/recovery/full/pending/validate.rs \
    'ticket.action.get(), input.get(), output.get()' 'ticket.action.get(), output.get(), input.get()' validate_pending_action_slots 'swap the recorded input and output'
caller_mutant vb_runtime/src/recovery/full/pending/validate.rs \
    'pin == found' 'pin != found' validate_pending_action_abi 'reverse digest agreement'
