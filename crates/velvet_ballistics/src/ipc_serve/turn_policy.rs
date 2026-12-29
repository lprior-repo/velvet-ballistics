pub(super) const TURN_LIMIT: std::time::Duration = std::time::Duration::from_millis(100);

/// The sockets may keep the engine waiting only while it has nothing to do.
pub(super) fn turn_wait(
    limit: std::time::Duration,
    now: std::time::Instant,
    next_work: Option<std::time::Instant>,
) -> std::time::Duration {
    next_work.map_or(limit, |at| at.saturating_duration_since(now).min(limit))
}

/// What a turn means for the server once its replies are out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterTurn {
    GoOn,
    Stop,
    /// The engine stopped in a drain that failed. Accepted commands may be lost.
    StopUnfinished,
}

pub(super) const fn after_turn(
    engine_runs: bool,
    replies_wait: bool,
    acknowledged: bool,
) -> AfterTurn {
    if engine_runs || replies_wait {
        AfterTurn::GoOn
    } else if acknowledged {
        AfterTurn::Stop
    } else {
        AfterTurn::StopUnfinished
    }
}
