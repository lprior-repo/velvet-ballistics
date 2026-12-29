const CALLS: [&str; 3] = [
    "scalar_need::wait_evidence",
    "scalar_need::wait_permits",
    "scalar_need::select_replay",
];
#[path = "crates/vb_storage/src/recovery/complete_scalar.rs"]
mod complete_scalar {
    fn replay_need(
        events: &[E],
        plan: &CompiledWorkflow,
        inputs: &[(SlotIdx, SlotValue)],
    ) -> RecoveryResult<ReplayNeed> {
        if !events
            .iter()
            .any(|event| matches!(event, E::StepStarted { .. }))
        {
            return Ok(ReplayNeed::None);
        }
        if events.iter().any(|event| {
            matches!(
                event,
                E::RetryCheckpoint { .. } | E::RetryTimerScheduled { .. }
            )
        }) {
            return Ok(ReplayNeed::None);
        }
        let digest = crate::inputs::compute_input_digest(inputs)
            .map_err(|e| invalid(plan.entry(), e.to_string()))?;
        let bound = events.iter().any(|event| match event {
            E::RunAdmission {
                input_digest: RunInputBinding::Digest(input),
                policy_pin: RunPolicyPin::Pinned(_),
                ..
            }
            | E::RunAdmissionBudget {
                input_digest: RunInputBinding::Digest(input),
                policy_pin: RunPolicyPin::Pinned(_),
                ..
            } => *input == digest,
            _ => false,
        });
        if !bound {
            if !inputs.is_empty() {
                return Err(invalid(plan.entry(), "scalar input binding mismatch"));
            }
            return Ok(ReplayNeed::None);
        }
        let mut repeated = false;
        let mut actions = false;
        let mut handled_action = false;
        let mut waits = false;
        let mut asks = false;
        let mut timed_asks = false;
        for raw in 0..plan.node_count() {
            let node = plan
                .node(StepIdx::new(raw))
                .ok_or_else(|| invalid(StepIdx::new(raw), "compiled node missing"))?;
            if node.routing.error.error_slot().is_some() {
                return Ok(ReplayNeed::None);
            }
            match node.kind {
                // A resolved wait advances along routing.next without a StepSucceeded
                // row. Replay the pair to recover the PC and charge the step once.
                K::WaitUntil { .. } => waits = true,
                K::RepeatStart { .. }
                | K::RepeatAttempt { .. }
                | K::RepeatCheck { .. }
                | K::RepeatFinish { .. } => repeated = true,
                K::Do { .. } if node.retry.is_none() => {
                    actions = true;
                    handled_action |= node.routing.error.handler().is_some();
                }
                K::Nop
                | K::SetConst { .. }
                | K::Copy { .. }
                | K::EvalExpr { .. }
                | K::Finish { .. }
                | K::Jump { .. }
                | K::Choose { .. }
                | K::ChooseSlot { .. } => {}
                // A pending ask has charged its step. Replay it so the frame keeps
                // that charge; the summary path would restart the count at zero.
                K::AskResume { .. }
                | K::Ask {
                    timeout_slot: vb_core::workflow::Deadline::Unset,
                    ..
                } => asks = true,
                K::Ask { .. } => timed_asks = true,
                _ => return Ok(ReplayNeed::None),
            }
        }
        if handled_action && !action_complete::success_after_dispatch(events) {
            return Ok(ReplayNeed::None);
        }
        // A tick budget can stop execution before the first wait.
        let success_cut = ends_after_success(events);
        let receipt = waits && !success_cut && has_replayable_wait(events, plan);
        if !scalar_need::wait_permits(waits, success_cut, receipt) {
            return Ok(ReplayNeed::None);
        }
        for event in events {
            if let E::SlotWrittenEvent {
                value: Some(bytes), ..
            } = event
            {
                let value: SlotValue =
                    crate::recovery::hydrate_support::decode_postcard_exact(bytes)
                        .map_err(|_| invalid(plan.entry(), "invalid scalar capture"))?;
                if matches!(
                    value,
                    SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_)
                ) {
                    return Ok(ReplayNeed::None);
                }
            }
        }
        // Keep the attempt scan lazy on summary-only histories.
        let first = !(repeated && actions)
            && (asks || timed_asks || repeated || actions || waits || success_cut)
            && events
                .iter()
                .all(|event| event.attempt().is_none_or(|attempt| attempt == 1));
        match scalar_need::select_replay(
            repeated,
            actions,
            waits,
            success_cut,
            asks,
            timed_asks,
            first,
        ) {
            scalar_need::Decision::Summary => Ok(ReplayNeed::None),
            scalar_need::Decision::CountOnly => Ok(ReplayNeed::CountOnly),
            scalar_need::Decision::Required => Ok(ReplayNeed::Required),
            scalar_need::Decision::UnprovenAttempt => {
                Err(invalid(plan.entry(), "unproven bound run attempt"))
            }
        }
    }

    fn ends_after_success(events: &[E]) -> bool {
        let last = events.iter().rev().find(|event| !keeps_position(event));
        matches!(last, Some(E::StepSucceeded { .. }))
    }

    /// Rows that leave the run where it stood.
    pub const fn keeps_position(event: &E) -> bool {
        matches!(
            event,
            E::RunResumed { .. }
                | E::GateOpenedEvent { .. }
                | E::GateDecisionEvent { .. }
                | E::GateOpenedBoundEvent { .. }
                | E::GateDecisionBoundEvent { .. }
        )
    }

    fn has_replayable_wait(events: &[E], plan: &CompiledWorkflow) -> bool {
        let terminated = matches!(
            events.last(),
            Some(E::RunCancelled { .. } | E::RunKilled { .. } | E::RunFailedEvent { .. })
        );
        let evidence = !terminated
            && events.iter().any(|event| match event {
                E::WaitScheduledEvent { .. } | E::WaitResolvedEvent { .. } => true,
                E::StepStarted { step, .. } => matches!(
                    plan.node(*step).map(|node| &node.kind),
                    Some(K::WaitUntil { .. })
                ),
                _ => false,
            });
        scalar_need::wait_evidence(terminated, evidence)
    }
}
