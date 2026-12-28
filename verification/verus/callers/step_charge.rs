const CALLS: [&str; 5] = [
    "step_charge::after",
    "step_charge::count",
    "step_charge::at_cut",
    "step_charge::begun",
    "step_charge::went_on",
];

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

    fn counters(&self, plan: &CompiledWorkflow) -> Option<(u64, u16)> {
        let ledger = self.ledger.as_ref().filter(|_| self.accepted)?;
        Some((ledger.at_cut(self.last_moves, plan)?, ledger.parallel))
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

impl Ledger {
    fn observe(&mut self, event: &E, plan: &CompiledWorkflow) -> Option<()> {
        if let E::RetryCheckpoint { attempt, .. } = event {
            if !self.failed || self.epoch.checked_add(1) != Some(*attempt) {
                return None;
            }
            self.epoch = *attempt;
            self.failed = false;
            return Some(());
        }
        if self.failed
            || (event.attempt().is_some_and(|attempt| attempt != self.epoch)
                && !attempt_is_not_the_run_attempt(event))
        {
            return None;
        }
        if matches!(event, E::RunFailedEvent { .. }) && self.at.stage == Stage::Ready {
            self.failed = true;
            return Some(());
        }
        let (step, row) = self.read(event, plan)?;
        let (at, charge) = step_charge::after(self.at, step.get(), row)?;
        self.executed = step_charge::count(self.executed, charge)?;
        self.at = at;
        if let E::ActionScheduledTicket { ticket, .. } = event {
            self.ticket = Some(*ticket);
        }
        self.observe_lanes(event, plan)
    }

    fn read(&self, event: &E, plan: &CompiledWorkflow) -> Option<(StepIdx, Row)> {
        let kind = |step| kind_of(step, plan, self.scope);
        Some(match event {
            E::StepStarted { step, .. } => (*step, Row::Started(kind(*step)?)),
            E::StepSucceeded { step, .. } => (*step, Row::Succeeded(kind(*step)?)),
            E::StepFailed { step, .. } => (*step, Row::Failed(failure_handler(*step, plan))),
            E::AskScheduledEvent { step, .. } => (*step, Row::Asked(kind(*step)?)),
            E::AskAnsweredEvent { step, .. } => (*step, Row::Answered),
            E::AskTimedOutEvent { step, .. } => (*step, Row::AskTimedOut),
            E::WaitScheduledEvent { step, .. } => (*step, Row::WaitScheduled(kind(*step)?)),
            E::WaitResolvedEvent { step, .. } => (*step, Row::WaitResolved(kind(*step)?)),
            E::RetryTimerScheduled { .. } => (StepIdx::ZERO, Row::RetryTimer),
            event if accounting_neutral(event) => (StepIdx::ZERO, Row::Neutral),
            _ => return self.read_action(event, plan),
        })
    }

    fn read_action(&self, event: &E, plan: &CompiledWorkflow) -> Option<(StepIdx, Row)> {
        Some(match event {
            E::ActionScheduledTicket { ticket, .. } => {
                let planned = matches!(plan.node(ticket.step)?.kind, K::Do { action, .. } if action == ticket.action);
                let fits = planned && self.scope.matches_dispatch_charge(*ticket, self.executed);
                (ticket.step, Row::Dispatched(fits))
            }
            E::ActionCompletedEnvelope { ticket, .. } => {
                (ticket.step, Row::Completed(self.ticket == Some(*ticket)))
            }
            E::ActionFailedEvent {
                step,
                action,
                attempt,
                ..
            } => {
                let dispatched = self.ticket.map(|t| (t.step, t.action, t.attempt));
                let same = dispatched == Some((*step, *action, *attempt));
                (*step, Row::ActionFailed(same))
            }
            _ => return None,
        })
    }

    fn at_cut(&self, last_moves: LastMoves, plan: &CompiledWorkflow) -> Option<u64> {
        let handler_next = matches!(self.at.stage, Stage::Started)
            && is_routed_handler_start(last_moves, plan, self.at.step);
        step_charge::at_cut(self.at.stage, self.executed, handler_next)
    }

}

fn is_routed_handler_start(last_moves: LastMoves, plan: &CompiledWorkflow, started: u16) -> bool {
    matches!(last_moves, LastMoves::StartedBehind(failed, step) if step == started
        && super::handler_route_for_failure(plan, StepIdx::new(failed))
            .is_some_and(|route| route.handler.get() == started))
}

impl AccountingScope {
    fn matches_dispatch_charge(self, ticket: ActionTicket, executed: u64) -> bool {
        ticket.seq.get() == executed || (matches!(self, Self::Summary) && ticket.attempt != 1)
    }

    fn unit_success(self, kind: &K) -> bool {
        match kind {
            K::Nop
            | K::SetConst { .. }
            | K::Copy { .. }
            | K::EvalExpr { .. }
            | K::BuildList { .. }
            | K::BuildObject { .. }
            | K::Choose { .. }
            | K::ChooseSlot { .. }
            | K::Jump { .. }
            | K::Finish { .. }
            | K::AskResume { .. }
            | K::ErrorHandler { .. }
            | K::RetryCheck { .. } => true,
            K::Do { .. } | K::Ask { .. } | K::WaitUntil { .. } | K::WaitEvent { .. } => false,
            _ => matches!(self, Self::RetryTimerCheckpoint),
        }
    }

}

fn kind_of(step: StepIdx, plan: &CompiledWorkflow, scope: AccountingScope) -> Option<Kind> {
    Some(match &plan.node(step)?.kind {
        K::WaitEvent { timeout_slot, .. } if timeout_slot.slot().is_none() => Kind::OpenWait,
        K::WaitUntil { .. } | K::WaitEvent { .. } => Kind::Wait,
        K::Do { .. } => Kind::Action,
        K::Ask { .. } => Kind::Ask,
        kind if scope.unit_success(kind) => Kind::Unit,
        _ => Kind::Unproven,
    })
}

fn failure_handler(step: StepIdx, plan: &CompiledWorkflow) -> Option<u16> {
    let node = plan.node(step)?;
    vb_core::engine::routes_step_failure(&node.kind).then_some(())?;
    node.routing.error.handler().map(StepIdx::get)
}

fn accounting_neutral(event: &E) -> bool {
    matches!(
        event,
        E::RunAdmission { .. }
            | E::RunAdmissionBudget { .. }
            | E::RunBudgetOriginEvent { .. }
            | E::TenantAdmissionEvent { .. }
            | E::CompatibilityDecisionEvent { .. }
            | E::PolicyDecisionEvent { .. }
            | E::GateOpenedEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateDecisionBoundEvent { .. }
            | E::RunResumed { .. }
            | E::SuspensionDeadlineEvent { .. }
            | E::SlotWrittenEvent { .. }
    )
}

}

