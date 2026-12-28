const CALLS: [&str; 1] = ["succession::follows"];

#[path = "crates/vb_runtime/src/runtime/recovery_product/immediate_retry.rs"]
mod immediate_retry {
fn matching_schedule(failed: &FailedAction<'_>) -> Option<ActionTicket> {
    failed.prefix.iter().rev().find_map(|event| match event {
        JournalEvent::ActionScheduledTicket { run, ticket, .. }
            if *run == failed.run
                && ticket.run == failed.run
                && ticket.step == failed.step
                && ticket.action == failed.action
                && ticket.attempt == failed.action_attempt =>
        {
            Some(*ticket)
        }
        _ => None,
    })
}

fn selected_failure_outcome(
    failed: &FailedAction<'_>,
    workflow: &CompiledWorkflow,
    ticket: ActionTicket,
) -> bool {
    let mut tail = failed
        .tail
        .iter()
        .filter(|event| !vb_storage::recovery::complete_scalar::keeps_position(event));
    match tail.next() {
        Some(JournalEvent::RunFailedEvent { run, attempt, .. }) => {
            *run == failed.run && *attempt == ticket.run_attempt
        }
        Some(JournalEvent::StepStarted {
            run, step, attempt, ..
        }) => {
            *run == failed.run
                && *attempt == ticket.run_attempt
                && (crate::recovery::handler_route_for_failure(workflow, failed.step)
                    .is_some_and(|route| route.handler == *step)
                    || selected_retry_ticket(failed, ticket, *step, tail.next()))
        }
        _ => false,
    }
}

fn selected_retry_ticket(
    failed: &FailedAction<'_>,
    previous: ActionTicket,
    step: StepIdx,
    following: Option<&JournalEvent>,
) -> bool {
    matches!(following, Some(JournalEvent::ActionScheduledTicket { run, ticket, .. })
        if step == failed.step
            && *run == failed.run
            && succession::follows(attempt_of(&previous), attempt_of(ticket)))
}

fn attempt_of(ticket: &ActionTicket) -> Attempt {
    Attempt {
        run: ticket.run.get(),
        step: ticket.step.get(),
        action: ticket.action.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
    }
}

}
