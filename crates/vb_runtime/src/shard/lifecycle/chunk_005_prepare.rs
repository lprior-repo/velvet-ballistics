use vb_core::ids::ActionId;

fn schedule_action_abi_digest(
    state: &RunState,
    action: ActionId,
) -> RuntimeResult<vb_core::ids::WorkflowDigest> {
    let contract = state
        .action_contracts
        .iter()
        .find(|c| c.id == action)
        .ok_or(RuntimeError::UnsupportedOperation {
            operation: "action_contract_missing",
        })?;
    crate::recovery::action_contract_abi_digest(contract)
}

fn awaiting_schedule_event(
    run: RunId,
    step: StepIdx,
    kind: PendingTimerKind,
) -> RuntimeJournalEvent {
    match kind {
        PendingTimerKind::Wait => RuntimeJournalEvent::WaitScheduled { run, step },
        PendingTimerKind::Ask => RuntimeJournalEvent::AskScheduled { run, step },
    }
}

pub(crate) fn awaiting_deadline(state: &RunState, step: StepIdx) -> std::time::Instant {
    let now = crate::shard::helpers::timer::monotonic_now();
    let Some(slot) = awaiting_timeout_slot(state, step) else {
        return now;
    };
    let Ok(value) = state.frame.read_slot(slot) else {
        return now;
    };
    let millis = awaiting_timeout_millis(value);
    saturating_await_deadline(now, std::time::Duration::from_millis(millis))
}

fn saturating_await_deadline(
    now: std::time::Instant,
    delay: std::time::Duration,
) -> std::time::Instant {
    if let Some(deadline) = now.checked_add(delay) {
        return deadline;
    }
    // Instant has a platform-specific range. On overflow, find the last
    // representable deadline between the known good and bad offsets.
    // Duration::MAX is less than 2^94 nanoseconds. Each bisection
    // removes at least one bit of uncertainty down to one nanosecond.
    const MAX_BISECTIONS: u32 = 94;
    let mut good = std::time::Duration::ZERO;
    let mut bad = delay;
    let mut latest = now;
    for _ in 0..MAX_BISECTIONS {
        let half = bad.saturating_sub(good).checked_div(2).unwrap_or_default();
        if half.is_zero() {
            break;
        }
        let candidate = good.saturating_add(half);
        if let Some(deadline) = now.checked_add(candidate) {
            good = candidate;
            latest = deadline;
        } else {
            bad = candidate;
        }
    }
    latest
}

fn awaiting_timeout_slot(state: &RunState, step: StepIdx) -> Option<vb_core::ids::SlotIdx> {
    let node = state.workflow.node(step)?;
    match &node.kind {
        vb_core::workflow::CompiledNodeKind::WaitUntil { deadline_slot } => Some(*deadline_slot),
        vb_core::workflow::CompiledNodeKind::WaitEvent {
            timeout_slot: vb_core::Deadline::Slot(slot),
            ..
        }
        | vb_core::workflow::CompiledNodeKind::Ask {
            timeout_slot: vb_core::Deadline::Slot(slot),
            ..
        } => Some(*slot),
        _ => None,
    }
}

fn awaiting_timeout_millis(value: &vb_core::value::SlotValue) -> u64 {
    match value {
        vb_core::value::SlotValue::I64(value) => u64::try_from((*value).max(0)).unwrap_or(0),
        vb_core::value::SlotValue::F64(value) => {
            let seconds = (*value).get().max(0.0) / 1000.0;
            std::time::Duration::try_from_secs_f64(seconds)
                .ok()
                .and_then(|duration| u64::try_from(duration.as_millis()).ok())
                .unwrap_or(u64::MAX)
        }
        _ => 0,
    }
}

#[cfg(test)]
mod await_deadline_tests {
    include!("await_deadline_tests.rs");
}
