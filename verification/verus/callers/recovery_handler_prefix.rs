const CALLS: [&str; 4] = [
    "recovery_handler_prefix::restorable",
    "recovery_handler_prefix::on_route",
    "recovery_handler_prefix::precedes_ask",
    "recovery_handler_prefix::ticket_fits",
];

#[path = "crates/vb_runtime/src/recovery/full/action_failure_routing.rs"]
mod action_failure_routing {
fn is_handler_ask_prefix(tail: &[JournalEvent], route: HandlerRoute) -> bool {
    let Some((JournalEvent::AskScheduledEvent { step, seq, .. }, preceding)) = tail.split_last()
    else {
        return false;
    };
    let handler = route.handler.get();
    let body = route.handler_body.map(StepIdx::get);
    recovery_handler_prefix::on_route(handler, body, step.get())
        && preceding.iter().all(|row| {
            use recovery_handler_prefix::BeforeAsk;
            let evidence = match row {
                JournalEvent::StepStarted { step, .. } => BeforeAsk::Started(step.get()),
                JournalEvent::StepSucceeded { step, .. } => BeforeAsk::Succeeded(step.get()),
                JournalEvent::SuspensionDeadlineEvent {
                    step, schedule_seq, ..
                } => BeforeAsk::Deadline(step.get(), schedule_seq.get()),
                row => BeforeAsk::Other(keeps_position(row)),
            };
            recovery_handler_prefix::precedes_ask(handler, body, step.get(), seq.get(), evidence)
        })
}

fn restorable_route(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    failed: StepIdx,
    action: ActionId,
) -> Option<HandlerRoute> {
    let state = recovered_step_state(seed, failed);
    let expected = match workflow.node(failed)?.kind {
        CompiledNodeKind::Do { action, .. } => Some(action.get()),
        _ => None,
    };
    if !recovery_handler_prefix::restorable(
        state == Some(RecoveredStepState::Running),
        state == Some(RecoveredStepState::Failed),
        expected,
        action.get(),
    ) {
        return None;
    }
    handler_route_for_failure(workflow, failed)
}

}

#[path = "crates/vb_runtime/src/recovery/full/action_failure_routing/prefix.rs"]
mod prefix {
impl<'a> FailedActionPrefix<'a> {
    fn matches_ticket(
        &self,
        workflow: &CompiledWorkflow,
        ticket: &vb_core::ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
    ) -> bool {
        workflow.node(self.step).is_some_and(|node| {
            let expected = match node.kind {
                CompiledNodeKind::Do { input, .. } => Some(input.get()),
                _ => None,
            };
            super::recovery_handler_prefix::ticket_fits(
                (expected, node.output.slot().map(SlotIdx::get)),
                input.get(),
                output.get(),
                (ticket.action.get(), ticket.attempt),
                (self.action.get(), self.attempt),
            )
        })
    }
}

}
