use super::{ActionScheduleEvidence, ActionTicket, invocation_kernel, row};

pub(super) fn immediate_restart(
    prefix: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    old: ActionTicket,
    next: ActionTicket,
) -> bool {
    use crate::JournalEvent as E;
    let Some(policy) = plan.node(old.step).and_then(|node| node.retry) else {
        return false;
    };
    if policy.delay_ms != 0
        || policy.max_attempts != old.capacity
        || vb_core::action::retry::next_attempt(old.attempt, old.attempt, old.capacity)
            != Some(next.attempt)
        || next.fencing_token <= old.fencing_token
    {
        return false;
    }
    // Like the scalar driver, ignore only rows that cannot advance the frame.
    let mut rows = prefix
        .iter()
        .rev()
        .filter(|row| !crate::recovery::complete_scalar::keeps_position(row));
    matches!(rows.next(), Some(E::StepStarted { run, step, attempt, .. })
        if (*run, *step, *attempt) == (old.run, old.step, old.run_attempt))
        && matches!(rows.next(), Some(E::ActionFailedEvent { run, step, action, attempt, .. })
            if (*run, *step, *action, *attempt) == (old.run, old.step, old.action, old.attempt))
}

pub(super) fn schedule(ticket: ActionTicket) -> invocation_kernel::Schedule {
    invocation_kernel::Schedule {
        run: ticket.run.get(),
        step: ticket.step.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
    }
}

pub(super) fn dispatches(
    plan: &vb_core::CompiledWorkflow,
    ticket: ActionTicket,
    old: &ActionScheduleEvidence,
) -> bool {
    let Some(node) = plan.node(ticket.step) else {
        return false;
    };
    let vb_core::CompiledNodeKind::Do { action, input } = node.kind else {
        return false;
    };
    invocation_kernel::dispatches(
        vb_core::action::action_ticket_has_valid_key(ticket),
        action == ticket.action,
        input == old.input,
        node.output.slot() == Some(old.output),
    )
}

/// Whether a loop around the step went back to its body since the step's last
/// invocation ended.
pub(super) fn crossed_loop(
    history: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> bool {
    let mut search = invocation_kernel::Search {
        crossed: false,
        next_start: None,
    };
    let mut prefix = history;
    while let Some((event, before)) = prefix.split_last() {
        prefix = before;
        match invocation_kernel::look_back(
            search,
            row(event, before, plan, previous),
            previous.step.get(),
            previous.run_attempt,
        ) {
            invocation_kernel::Look::Further(next) => search = next,
            invocation_kernel::Look::Decided(crossed) => return crossed,
        }
    }
    false
}
