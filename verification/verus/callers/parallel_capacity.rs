const CALLS: [&str; 4] = [
    "parallel_capacity::enter",
    "parallel_capacity::leave",
    "parallel_capacity::within_limit",
    ".parallel_with",
];

#[path = "crates/vb_core/src/frame/parts/impl_002_accessors.rs"]
mod impl_002_accessors {
impl RunFrame {
    pub fn parallel_with(&self, count: u16) -> CoreResult<u16> {
        let limit = self.max_parallel_in_flight;
        match parallel_capacity::enter(self.parallel_in_flight, count, limit) {
            Room::Lanes(lanes) => Ok(lanes),
            Room::OverLimit => Err(CoreError::ParallelLimitExceeded { limit }),
            Room::Overflow => Err(CoreError::InternalInvariantViolation {
                reason: "parallel_in_flight overflow".into(),
            }),
        }
    }

    pub fn add_parallel_in_flight(&mut self, count: u16) -> CoreResult<()> {
        self.parallel_in_flight = self.parallel_with(count)?;
        Ok(())
    }

    pub fn sub_parallel_in_flight(&mut self, count: u16) -> CoreResult<()> {
        self.parallel_in_flight = parallel_capacity::leave(self.parallel_in_flight, count).ok_or(
            CoreError::InternalInvariantViolation {
                reason: "parallel_in_flight underflow".into(),
            },
        )?;
        Ok(())
    }

}
}

#[path = "crates/vb_runtime/src/primitives/together.rs"]
mod together {
pub fn together_start(
    run: &mut RunFrame,
    store: &mut ValueStore,
    branches: &[StepIdx],
    _join: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let (count, iter_output, first_branch) = validate_together_start(run, branches, output)?;
    let state = store.insert_list(Vec::<SlotValue>::new().into_boxed_slice())?;
    run.write_slot(iter_output, SlotValue::List(state))?;
    run.add_parallel_in_flight(count)?;
    jump_to(run, first_branch)
}

fn validate_together_start(
    run: &RunFrame,
    branches: &[StepIdx],
    output: Option<SlotIdx>,
) -> Result<(u16, SlotIdx, StepIdx), EngineError> {
    let count = validate_parallel_capacity(run, branches)?;
    let (iter_output, first_branch) = validate_together_targets(run, branches, output)?;
    Ok((count, iter_output, first_branch))
}

fn validate_parallel_capacity(run: &RunFrame, branches: &[StepIdx]) -> Result<u16, EngineError> {
    let count = u16::try_from(branches.len())
        .map_err(|_| EngineError::TogetherBranchLimitExceeded { max: u16::MAX })?;
    if count == 0 {
        return Err(EngineError::InvalidCompiledWorkflow {
            reason: "together_start requires at least one branch",
        });
    }
    run.parallel_with(count).map(|_lanes| count)
}

pub fn together_join(
    run: &mut RunFrame,
    store: &mut ValueStore,
    branch_count: impl Into<BranchCount>,
    accumulator: SlotIdx,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    let branch_count = branch_count.into();
    let out = require_output(output, step)?;
    let target = require_next_step(run, next, step)?;
    let count = branch_count.get();
    if run.parallel_in_flight() < count {
        return Err(EngineError::InternalInvariantViolation {
            reason: "parallel_in_flight underflow".into(),
        });
    }
    preflight_slot_writes(run, &[out], target)?;
    let (final_list, combined_taint) = collect_join_result(run, store, accumulator, out)?;
    run.write_slot_with_taint(out, final_list, combined_taint)?;
    run.sub_parallel_in_flight(count)?;
    jump_to(run, target)
}

}

// Recovery checks one lane before recording a new ticket. A full frame may
// still compare a held, unresolved ticket for exact equality. Only Duplicate
// skips charging. Apply always goes through the checked one-lane addition.
#[path = "crates/vb_storage/src/recovery/hydrate_support/apply_action.rs"]
mod apply_action {
pub(crate) fn apply_action_scheduled_ticket(
    frame: &mut vb_core::RunFrame,
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(vb_core::ActionId, vb_core::WorkflowDigest)],
) -> RecoveryResult<ApplyOutcome> {
    let JournalEvent::ActionScheduledTicket {
        run,
        ticket,
        input,
        output,
        action_abi_digest,
        ..
    } = event
    else {
        return Ok(ApplyOutcome::NotApplicable);
    };
    verify_action_ticket_event(*run, *ticket)?;
    check_action_abi_digest_against_expected(
        ticket.action,
        *action_abi_digest,
        expected_action_abi_digests,
    )?;
    // Only an unresolved, already-held schedule can be a no-cost duplicate.
    // Check capacity before the tracker records a new schedule or consumes a retry.
    if frame.parallel_with(1).is_err()
        && (tracker.is_resolved(ticket.action, ticket.step)
            || tracker
                .scheduled_slots(ticket.action, ticket.step)
                .is_none())
    {
        return Err(RecoveryError::ReplayDivergence {
            step: ticket.step,
            detail: "parallel_in_flight overflow".to_owned(),
        });
    }
    let effect =
        tracker.mark_scheduled_ticket_effect(*ticket, *input, *output, *action_abi_digest)?;
    if effect == ActionReplayEffect::Duplicate {
        return Ok(ApplyOutcome::Skipped);
    }
    frame
        .add_parallel_in_flight(1)
        .map_err(|_e| RecoveryError::ReplayDivergence {
            step: ticket.step,
            detail: "parallel_in_flight overflow".to_owned(),
        })?;
    Ok(ApplyOutcome::Executed)
}
}
