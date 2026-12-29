mod recovery_suspension_range;

use vb_core::ids::StepIdx;
use vb_core::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::recovery::{RecoveredStepState, RecoveryFrameSeed};

use super::boundary::{RecoveredOpenAsk, RecoveredTimerSuspension};
use super::event_wait::RecoveredOpenWaitEvent;
use super::suspension_rows::SuspensionRows;

pub(super) fn recoverable_open_ask_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    rows: &SuspensionRows,
) -> Option<RecoveredOpenAsk> {
    let mut current = None;
    for entry in seed
        .steps
        .iter()
        .filter(|entry| entry.state == RecoveredStepState::Asking)
    {
        let ask = recoverable_open_ask(seed, workflow, entry.step, rows)?;
        if let Some(existing) = current
            && existing != ask
        {
            return None;
        }
        current = Some(ask);
    }
    current
}

fn recoverable_open_ask(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    step: StepIdx,
    rows: &SuspensionRows,
) -> Option<RecoveredOpenAsk> {
    let (boundary_seq, _) = recoverable_ask_schedule(seed, workflow, step, rows, false)?;
    Some(RecoveredOpenAsk::new(step, boundary_seq))
}

pub(super) fn recoverable_timed_ask_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    rows: &SuspensionRows,
) -> Option<RecoveredTimerSuspension> {
    let mut current = None;
    for entry in seed
        .steps
        .iter()
        .filter(|entry| entry.state == RecoveredStepState::Asking)
    {
        let ask = recoverable_timed_ask(seed, workflow, entry.step, rows)?;
        if let Some(existing) = current
            && existing != ask
        {
            return None;
        }
        current = Some(ask);
    }
    current
}

fn recoverable_timed_ask(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    step: StepIdx,
    rows: &SuspensionRows,
) -> Option<RecoveredTimerSuspension> {
    let (boundary_seq, _) = recoverable_ask_schedule(seed, workflow, step, rows, true)?;
    Some(timer_suspension(step, rows, boundary_seq))
}

fn recoverable_ask_schedule(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    step: StepIdx,
    rows: &SuspensionRows,
    timed: bool,
) -> Option<(vb_storage::EventSeq, u16)> {
    if seed.pc != step {
        return None;
    }
    let (_, _, timeout_slot) = workflow.ask_resume(step)?;
    if timed != timeout_slot.is_some() {
        return None;
    }
    rows.ask(step)
        .filter(|(seq, _)| seq_in_seed_range(seed, *seq))
}

pub(super) fn recoverable_open_wait_event_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    rows: &SuspensionRows,
) -> Option<RecoveredOpenWaitEvent> {
    let step = seed.pc;
    let entry = seed.steps.iter().find(|entry| entry.step == step)?;
    recovery_suspension_range::open_event(
        entry.state == RecoveredStepState::Running,
        entry.state == RecoveredStepState::Waiting,
        untimed_wait_node(workflow, step),
        rows.wait(step).is_some(),
        rows.has_started(step),
    )
    .then_some(RecoveredOpenWaitEvent::new(step))
}

fn untimed_wait_node(workflow: &CompiledWorkflow, step: StepIdx) -> bool {
    workflow.node(step).is_some_and(|node| {
        matches!(
            node.kind,
            CompiledNodeKind::WaitEvent { timeout_slot, .. }
                if timeout_slot.slot().is_none()
        )
    })
}

pub(super) fn recoverable_waiting_timer_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    rows: &SuspensionRows,
) -> Option<RecoveredTimerSuspension> {
    let mut current = None;
    for entry in seed
        .steps
        .iter()
        .filter(|entry| entry.state == RecoveredStepState::Waiting)
    {
        let timer = recoverable_waiting_timer(seed, workflow, entry.step, rows)?;
        if let Some(existing) = current
            && existing != timer
        {
            return None;
        }
        current = Some(timer);
    }
    current
}

fn recoverable_waiting_timer(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    step: StepIdx,
    rows: &SuspensionRows,
) -> Option<RecoveredTimerSuspension> {
    let node = workflow.node(step)?;
    let (boundary_seq, _) = rows.wait(step)?;
    let timed_event = matches!(node.kind, CompiledNodeKind::WaitEvent { timeout_slot, .. }
        if timeout_slot.slot().is_some());
    recovery_suspension_range::timer(
        seed.pc.get(),
        step.get(),
        matches!(node.kind, CompiledNodeKind::WaitUntil { .. }),
        timed_event,
        node.routing.next.step().is_some(),
        seq_in_seed_range(seed, boundary_seq),
    )
    .then(|| timer_suspension(step, rows, boundary_seq))
}

fn timer_suspension(
    step: StepIdx,
    rows: &SuspensionRows,
    boundary_seq: vb_storage::EventSeq,
) -> RecoveredTimerSuspension {
    RecoveredTimerSuspension::new(step, boundary_seq, rows.deadline(step, boundary_seq))
}

fn seq_in_seed_range(seed: &RecoveryFrameSeed, seq: vb_storage::EventSeq) -> bool {
    recovery_suspension_range::contains(
        seed.summary.first_seq.get(),
        seq.get(),
        seed.summary.last_seq.get(),
    )
}

#[cfg(test)]
mod suspension_controls;
