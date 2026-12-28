use vb_core::ids::StepIdx;
use vb_core::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::recovery::{RecoveredStepState, RecoveryFrameSeed};

use super::boundary::{RecoveredOpenAsk, RecoveredTimerSuspension};
use super::event_wait::RecoveredOpenWaitEvent;
use super::full_ask_schedule::pending_ask_schedule_for_step;
use super::full_wait_schedule::pending_wait_schedule_for_step;

pub(super) fn recoverable_open_ask_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredOpenAsk> {
    let mut current = None;
    for entry in seed
        .steps
        .iter()
        .filter(|entry| entry.state == RecoveredStepState::Asking)
    {
        let ask = recoverable_open_ask(seed, workflow, entry.step, events)?;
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
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredOpenAsk> {
    let (boundary_seq, _) = recoverable_ask_schedule(seed, workflow, step, events, false)?;
    Some(RecoveredOpenAsk::new(step, boundary_seq))
}

pub(super) fn recoverable_timed_ask_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredTimerSuspension> {
    let mut current = None;
    for entry in seed
        .steps
        .iter()
        .filter(|entry| entry.state == RecoveredStepState::Asking)
    {
        let ask = recoverable_timed_ask(seed, workflow, entry.step, events)?;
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
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredTimerSuspension> {
    let (boundary_seq, _) = recoverable_ask_schedule(seed, workflow, step, events, true)?;
    Some(timer_suspension(seed, step, events, boundary_seq))
}

fn recoverable_ask_schedule(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    step: StepIdx,
    events: &[vb_storage::JournalEvent],
    timed: bool,
) -> Option<(vb_storage::EventSeq, u16)> {
    if seed.pc != step {
        return None;
    }
    let (_, _, timeout_slot) = workflow.ask_resume(step)?;
    if timed != timeout_slot.is_some() {
        return None;
    }
    pending_ask_schedule_for_step(events, seed.summary.run, step)
        .filter(|(seq, _)| seq_in_seed_range(seed, *seq))
}

pub(super) fn recoverable_open_wait_event_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredOpenWaitEvent> {
    let step = seed.pc;
    let entry = seed.steps.iter().find(|entry| entry.step == step)?;
    if !matches!(
        entry.state,
        RecoveredStepState::Running | RecoveredStepState::Waiting
    ) || !untimed_wait_node(workflow, step)
    {
        return None;
    }
    if pending_wait_schedule_for_step(events, seed.summary.run, step).is_some() {
        return None;
    }
    durable_wait_start(seed, events, step).then_some(RecoveredOpenWaitEvent::new(step))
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

fn durable_wait_start(
    seed: &RecoveryFrameSeed,
    events: &[vb_storage::JournalEvent],
    step: StepIdx,
) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            vb_storage::JournalEvent::StepStarted {
                run,
                seq,
                step: started,
                ..
            } if *run == seed.summary.run && *started == step && seq_in_seed_range(seed, *seq)
        )
    })
}

pub(super) fn recoverable_waiting_timer_boundary(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredTimerSuspension> {
    let mut current = None;
    for entry in seed
        .steps
        .iter()
        .filter(|entry| entry.state == RecoveredStepState::Waiting)
    {
        let timer = recoverable_waiting_timer(seed, workflow, entry.step, events)?;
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
    events: &[vb_storage::JournalEvent],
) -> Option<RecoveredTimerSuspension> {
    if seed.pc != step {
        return None;
    }
    let node = workflow.node(step)?;
    match node.kind {
        CompiledNodeKind::WaitUntil { .. } => {}
        CompiledNodeKind::WaitEvent { timeout_slot, .. } if timeout_slot.slot().is_some() => {}
        _ => return None,
    }
    node.routing.next.step()?;
    let (boundary_seq, _) = pending_wait_schedule_for_step(events, seed.summary.run, step)?;
    if !seq_in_seed_range(seed, boundary_seq) {
        return None;
    }
    Some(timer_suspension(seed, step, events, boundary_seq))
}

fn timer_suspension(
    seed: &RecoveryFrameSeed,
    step: StepIdx,
    events: &[vb_storage::JournalEvent],
    boundary_seq: vb_storage::EventSeq,
) -> RecoveredTimerSuspension {
    let deadline = suspension_deadline(events, seed.summary.run, step, boundary_seq);
    RecoveredTimerSuspension::new(step, boundary_seq, deadline)
}

/// The journaled deadline of the schedule at `boundary_seq`. A deadline whose schedule
/// never became durable names another row and is not used.
fn suspension_deadline(
    events: &[vb_storage::JournalEvent],
    run: vb_core::RunId,
    step: StepIdx,
    boundary_seq: vb_storage::EventSeq,
) -> Option<u64> {
    events.iter().rev().find_map(|event| match event {
        vb_storage::JournalEvent::SuspensionDeadlineEvent {
            run: owner,
            step: timed,
            schedule_seq,
            deadline_unix_ms,
            ..
        } if *owner == run && *timed == step && *schedule_seq == boundary_seq => {
            Some(*deadline_unix_ms)
        }
        _ => None,
    })
}

fn seq_in_seed_range(seed: &RecoveryFrameSeed, seq: vb_storage::EventSeq) -> bool {
    seq >= seed.summary.first_seq && seq <= seed.summary.last_seq
}
