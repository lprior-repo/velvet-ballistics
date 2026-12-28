const CALLS: [&str; 1] = ["handler_start_kernel::after"];

#[path = "crates/vb_runtime/src/recovery/full/frame_counters.rs"]
mod frame_counters {
impl ChargeRows {
    pub(crate) fn push(&mut self, event: &E, plan: &CompiledWorkflow) {
        self.last_moves = handler_start_kernel::after(self.last_moves, last_move(event));
        let observed = if self.accepted {
            self.ledger
                .as_mut()
                .and_then(|ledger| ledger.observe(event, plan))
        } else {
            self.accepted = true;
            matches!(event, E::RunAccepted { seq, .. } if seq.get() == 0).then_some(())
        };
        if observed.is_none() {
            self.ledger = None;
        }
    }

}

fn last_move(event: &E) -> Move {
    match event {
        event if keeps_position(event) => Move::None,
        E::ActionFailedEvent { step, .. } => Move::ActionFailed(step.get()),
        E::StepStarted { step, .. } => Move::Started(step.get()),
        _ => Move::Other,
    }
}

fn is_routed_handler_start(last_moves: LastMoves, plan: &CompiledWorkflow, started: u16) -> bool {
    matches!(last_moves, LastMoves::StartedBehind(failed, step) if step == started
        && super::handler_route_for_failure(plan, StepIdx::new(failed))
            .is_some_and(|route| route.handler.get() == started))
}

}

