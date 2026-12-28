const CALLS: [&str; 1] = ["push_limit::push"];

#[path = "crates/vb_storage/src/journal/replay.rs"]
mod replay {
pub(crate) fn classify_replay_push_len(
    current_len: usize,
    limit: EventReplayLimit,
) -> ReplayPushLimitDecision {
    push_limit::push(current_len, limit.max_events())
}

fn push_replay_event(
    replay: &mut Vec<JournalEvent>,
    run: vb_core::RunId,
    limit: EventReplayLimit,
    event: JournalEvent,
) -> Result<(), JournalError> {
    let observed = match classify_replay_push_len(replay.len(), limit) {
        ReplayPushLimitDecision::Accept { observed } => observed,
        ReplayPushLimitDecision::TooMany { limit, observed } => {
            return Err(JournalError::TooManyEvents {
                run,
                limit,
                observed,
            });
        }
    };
    replay
        .try_reserve(1)
        .map_err(|_| JournalError::ReplayAllocationFailed {
            run,
            requested: observed,
        })?;
    replay.push(event);
    Ok(())
}

}

#[path = "crates/vb_storage/src/journal/core.rs"]
mod core {
impl EventReplayLimit {
    pub const fn new(max_events: usize) -> Option<Self> {
        use super::replay::ReplayPushLimitDecision;
        match super::replay::push_limit::push(0, max_events) {
            ReplayPushLimitDecision::Accept { .. } => Some(Self { max_events }),
            ReplayPushLimitDecision::TooMany { .. } => None,
        }
    }
}
}
