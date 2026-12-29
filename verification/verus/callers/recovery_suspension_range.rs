const CALLS: [&str; 3] = [
    "recovery_suspension_range::contains",
    "recovery_suspension_range::open_event",
    "recovery_suspension_range::timer",
];

#[path = "crates/vb_runtime/src/recovery/full/suspended.rs"]
mod suspended {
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

    fn seq_in_seed_range(seed: &RecoveryFrameSeed, seq: vb_storage::EventSeq) -> bool {
        recovery_suspension_range::contains(
            seed.summary.first_seq.get(),
            seq.get(),
            seed.summary.last_seq.get(),
        )
    }
}
