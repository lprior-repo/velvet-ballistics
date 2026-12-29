# Run with the shared mutation helpers in a disposable checkout.
kernel_mutant recovery_replay_step_limit vb_storage/src/recovery/complete_scalar/driver/events/recovery_replay_step_limit.rs \
    '    executed <= maximum' '    executed < maximum' 'refuse a row exactly at the step limit'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events.rs \
    'within(self.frame.executed(), self.max_total_steps)' 'within(self.max_total_steps, self.frame.executed())' validate_step_budget 'reverse used and allowed step counts'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events.rs \
    'validate_numeric(*deadline, "deadline")' 'validate_numeric(vb_core::SlotValue::I64(0), "deadline")' apply_wait_event 'accept nonnumeric dynamic deadlines'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events.rs \
    'self.validate_step_budget()' 'Ok(())' apply_row 'omit post-dispatch budget enforcement'
