# VB-252: run with the mutation helpers in an isolated copy.
kernel_mutant call_mode vb_runtime/src/shard/helpers/call_mode.rs \
    '    remaining > 0' '    remaining >= 0' 'VB-252 allow an effect with no completion slot'
caller_mutant vb_runtime/src/runtime/registered_executor.rs \
    '!call_mode::completion_fits(remaining)' 'false' execute_registered_action 'VB-252 skip completion backpressure'
