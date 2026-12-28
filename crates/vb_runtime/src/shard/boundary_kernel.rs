#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a run does on the step it stands on.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pause {
    Asking,
    Waiting,
    Other,
}

/// What a timer was set for.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimerUse {
    Wait,
    Ask,
}

/// The step that a timer names.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimedStep {
    /// A wait, and whether a step follows it.
    Wait {
        followed: bool,
    },
    /// A question, and whether it may time out.
    Ask {
        may_time_out: bool,
    },
    /// An action, and whether its retry waits.
    Action {
        delays_retry: bool,
    },
    Other,
}

/// Whether the question of step `asked` is the one that the run waits on.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (recorded == asked && standing == asked && pause is Asking),
))]
pub(crate) const fn ask_is_open(recorded: u16, standing: u16, asked: u16, pause: Pause) -> bool {
    recorded == asked && standing == asked && matches!(pause, Pause::Asking)
}

/// Whether the timer of a run fits its question: a question that may time out
/// has its own timer, and any other question has none.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match armed {
        Some((step, used)) => may_time_out && step == asked && used is Ask,
        None => !may_time_out,
    }),
))]
pub(crate) const fn ask_timer_fits(
    may_time_out: bool,
    armed: Option<(u16, TimerUse)>,
    asked: u16,
) -> bool {
    match armed {
        Some((step, TimerUse::Ask)) => may_time_out && step == asked,
        Some((_, TimerUse::Wait)) => false,
        None => !may_time_out,
    }
}

/// Whether a timer may act on the step that it names. A question and a delayed
/// retry must still be what the run stands on.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (used, step) {
        (TimerUse::Wait, TimedStep::Wait { followed }) => followed,
        (TimerUse::Ask, TimedStep::Ask { may_time_out }) =>
            may_time_out && standing == named && pause is Asking,
        (TimerUse::Wait, TimedStep::Action { delays_retry }) =>
            delays_retry && standing == named && pause is Waiting,
        _ => false,
    }),
))]
pub(crate) const fn timer_may_fire(
    used: TimerUse,
    step: TimedStep,
    named: u16,
    standing: u16,
    pause: Pause,
) -> bool {
    match (used, step) {
        (TimerUse::Wait, TimedStep::Wait { followed }) => followed,
        (TimerUse::Ask, TimedStep::Ask { may_time_out }) => {
            may_time_out && standing == named && matches!(pause, Pause::Asking)
        }
        (TimerUse::Wait, TimedStep::Action { delays_retry }) => {
            delays_retry && standing == named && matches!(pause, Pause::Waiting)
        }
        _ => false,
    }
}

/// Whether a due timer ends its run: the wait is over and no step follows it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (used is Wait && step == TimedStep::Wait { followed: false }),
))]
pub(crate) const fn timer_ends_run(used: TimerUse, step: TimedStep) -> bool {
    matches!(
        (used, step),
        (TimerUse::Wait, TimedStep::Wait { followed: false })
    )
}

/// Whether a run stands on a delayed retry that its own timer resolves.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (armed == Some((standing, TimerUse::Wait))
        && step == TimedStep::Action { delays_retry: true }),
))]
pub(crate) const fn resolves_retry(
    armed: Option<(u16, TimerUse)>,
    standing: u16,
    step: TimedStep,
) -> bool {
    match (armed, step) {
        (Some((named, TimerUse::Wait)), TimedStep::Action { delays_retry }) => {
            delays_retry && named == standing
        }
        _ => false,
    }
}

/// What a step waits for when a run stops on it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Awaited {
    Time,
    Event { may_time_out: bool },
    Answer { may_time_out: bool },
    Nothing,
}

/// Whether the step needs a timer before the run may rest on it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (awaited is Time || awaited == Awaited::Event { may_time_out: true }
        || awaited == Awaited::Answer { may_time_out: true }),
))]
pub(crate) const fn needs_timer(awaited: Awaited) -> bool {
    match awaited {
        Awaited::Time => true,
        Awaited::Event { may_time_out } | Awaited::Answer { may_time_out } => may_time_out,
        Awaited::Nothing => false,
    }
}
