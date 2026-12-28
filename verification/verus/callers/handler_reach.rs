const CALLS: [&str; 3] = [
    "handler_reach::next_stage",
    "handler_reach::adjacent",
    "handler_reach::goes_on_with",
];

#[path = "crates/vb_runtime/src/recovery/full/action_failure_routing.rs"]
mod action_failure_routing {
pub(crate) fn handler_route_for_failure(
    workflow: &CompiledWorkflow,
    failed: StepIdx,
) -> Option<HandlerRoute> {
    let (handler, error_slot) = find_error_handler_for_failure(workflow, failed)?;
    let handler_body = match workflow.node(handler)?.kind {
        // A wrapper that is its own body leaves no work to anybody.
        CompiledNodeKind::ErrorHandler { body, .. } if body != handler => Some(body),
        _ => None,
    };
    Some(HandlerRoute {
        handler,
        handler_body,
        error_slot,
    })
}

fn started_handler_pc(
    workflow: &CompiledWorkflow,
    route: HandlerRoute,
    failed_at: EventSeq,
    tail: &[JournalEvent],
    attempt: Option<u16>,
    stands_there: bool,
) -> Option<StepIdx> {
    let steps = Route {
        handler: route.handler.get(),
        work: route.handler_body.unwrap_or(route.handler).get(),
    };
    let (mut stage, mut last) = (Stage::Failed, failed_at.get());
    for event in tail {
        let seq = event.seq().get();
        if !handler_reach::adjacent(last, seq) {
            return None;
        }
        stage = handler_reach::next_stage(steps, stage, handler_row(workflow, event, attempt))?;
        last = seq;
    }
    handler_reach::goes_on_with(steps, stage, stands_there).map(StepIdx::new)
}

fn handler_row(workflow: &CompiledWorkflow, event: &JournalEvent, attempt: Option<u16>) -> Row {
    match event {
        JournalEvent::StepStarted {
            step, attempt: at, ..
        } => Row::Started {
            step: step.get(),
            fits: attempt == Some(*at),
        },
        JournalEvent::StepSucceeded { step, output, .. } => Row::Succeeded {
            step: step.get(),
            fits: workflow
                .node(*step)
                .is_some_and(|node| node.output.slot().unwrap_or(SlotIdx::ZERO) == *output),
        },
        // Ask rows use their own attempt field, not the run attempt on StepStarted.
        JournalEvent::AskScheduledEvent { step, attempt, .. } => Row::Asked {
            step: step.get(),
            fits: *attempt == 1 && is_ask(workflow, *step),
        },
        JournalEvent::SuspensionDeadlineEvent { step, .. } => Row::Timed { step: step.get() },
        event if keeps_position(event) => Row::Aside,
        _ => Row::Other,
    }
}

fn is_ask(workflow: &CompiledWorkflow, step: StepIdx) -> bool {
    workflow
        .node(step)
        .is_some_and(|node| matches!(node.kind, CompiledNodeKind::Ask { .. }))
}

}

#[path = "crates/vb_runtime/src/recovery/full/action_failure_routing/prefix.rs"]
mod prefix {
impl<'a> FailedActionPrefix<'a> {
    pub(super) fn handler_pc(
        &self,
        workflow: &CompiledWorkflow,
        route: HandlerRoute,
        current_pc: StepIdx,
    ) -> RecoveryResult<Option<StepIdx>> {
        let pc = started_handler_pc(
            workflow,
            route,
            self.seq,
            self.tail,
            self.run_attempt(workflow),
            current_pc == self.step,
        );
        if pc.is_none() && is_handler_ask_prefix(self.tail, route) {
            return Err(RecoveryError::ReplayDivergence {
                step: self.step,
                detail: "pending Ask does not follow the checked action failure route".into(),
            });
        }
        Ok(pc)
    }

}
}
