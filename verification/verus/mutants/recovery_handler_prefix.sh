# Source with the mutation helpers in an isolated copy.
kernel_mutant recovery_handler_prefix vb_runtime/src/recovery/full/action_failure_routing/recovery_handler_prefix.rs \
    '(running || failed) && matches!' 'running && matches!' 'lose a failed step'
kernel_mutant recovery_handler_prefix vb_runtime/src/recovery/full/action_failure_routing/recovery_handler_prefix.rs \
    '        && ticket.1 == failure.1' '        && ticket.1 <= failure.1' 'permit an older ticket'
kernel_mutant recovery_handler_prefix vb_runtime/src/recovery/full/action_failure_routing/recovery_handler_prefix.rs \
    'step == handler || matches!' 'step != handler || matches!' 'accept an unrelated Ask step'
kernel_mutant recovery_handler_prefix vb_runtime/src/recovery/full/action_failure_routing/recovery_handler_prefix.rs \
    'at == seq && s == ask' 'at == seq || s == ask' 'allow an unrelated deadline'
caller_mutant vb_runtime/src/recovery/full/action_failure_routing.rs \
    'state == Some(RecoveredStepState::Failed),' 'state == Some(RecoveredStepState::Waiting),' restorable_route 'route a waiting step'
caller_mutant vb_runtime/src/recovery/full/action_failure_routing.rs \
    'preceding.iter().all(' 'preceding.iter().any(' is_handler_ask_prefix 'ignore an invalid prefix row'
caller_mutant vb_runtime/src/recovery/full/action_failure_routing/prefix.rs \
    '(ticket.action.get(), ticket.attempt),' '(ticket.action.get(), self.attempt),' matches_ticket 'compare the failure attempt to itself'
