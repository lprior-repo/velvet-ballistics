# Run with the gate's mutation helpers in an isolated tree.
kernel_mutant recovery_pending_effect vb_runtime/src/recovery/full/pending/events/pending_effect.rs \
    'step == row_step && action == row_action' 'step == row_step || action == row_action' 'accept a partial action key'
kernel_mutant recovery_pending_effect vb_runtime/src/recovery/full/pending/events/pending_effect.rs \
    'run == row_run && same_action' 'run != row_run && same_action' 'invert resolution ownership'
caller_mutant vb_runtime/src/recovery/full/pending/events.rs \
    'ticket_event.ticket.action.get(),' 'entry.action.get(),' scheduled_ticket_event_for_entry 'ignore the scheduled action'
caller_mutant vb_runtime/src/recovery/full/pending/events.rs \
    'event.run_id().get(),' 'expected_run.get(),' resolved_pending_action_effect 'clear a ticket on a foreign row'
caller_mutant vb_runtime/src/recovery/full/pending/events.rs \
    'return Ok(effect);' 'return Ok(PendingActionEventEffect::Irrelevant);' pending_action_event_effect 'drop validated schedules'
