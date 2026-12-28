#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The steps that the plan names for a failure. A handler that is a wrapper
/// leaves the work to another step; any other handler does it itself. So does a
/// wrapper whose body is itself, which a stored plan may have.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Route {
    pub(super) handler: u16,
    pub(super) work: u16,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (route.work != route.handler),
))]
const fn wrapped(route: Route) -> bool {
    route.work != route.handler
}

/// How far the journal says that the handler of a failure came.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Stage {
    /// Nothing behind the failure belongs to its handler.
    Failed,
    HandlerBegan,
    WrapperDone,
    WorkBegan,
    /// The deadline of a timed ask goes in front of its question.
    Timed,
    /// The question of the step that does the work is open.
    Asking,
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Row {
    /// `fits`: started in the run attempt of the failed action.
    Started {
        step: u16,
        fits: bool,
    },
    /// `fits`: succeeded into the slot that the plan gives the step.
    Succeeded {
        step: u16,
        fits: bool,
    },
    Timed {
        step: u16,
    },
    /// `fits`: the plan makes the step an ask, and this is its first question.
    Asked {
        step: u16,
        fits: bool,
    },
    /// Leaves the run where it stands: a resume, or a gate that opens or closes.
    Aside,
    Other,
}

/// The stage after one more row, or nothing when the row is not the next part
/// of this handler.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match (stage, row) {
        (Stage::Failed, Row::Started { step, fits: true }) =>
            if step == route.handler { Some(Stage::HandlerBegan) } else { None },
        (Stage::HandlerBegan | Stage::WrapperDone, Row::Started { step, fits: true }) =>
            if route.work != route.handler && step == route.work { Some(Stage::WorkBegan) } else { None },
        (Stage::HandlerBegan, Row::Succeeded { step, fits: true }) =>
            if route.work != route.handler && step == route.handler { Some(Stage::WrapperDone) } else { None },
        (Stage::HandlerBegan, Row::Asked { step, fits: true }) =>
            if route.work == route.handler && step == route.work { Some(Stage::Asking) } else { None },
        (Stage::HandlerBegan, Row::Timed { step }) =>
            if route.work == route.handler && step == route.work { Some(Stage::Timed) } else { None },
        (Stage::WorkBegan, Row::Timed { step }) =>
            if step == route.work { Some(Stage::Timed) } else { None },
        (Stage::WorkBegan | Stage::Timed, Row::Asked { step, fits: true }) =>
            if step == route.work { Some(Stage::Asking) } else { None },
        (_, Row::Aside) => Some(stage),
        _ => None,
    },
))]
pub(super) const fn next_stage(route: Route, stage: Stage, row: Row) -> Option<Stage> {
    let (expected, next) = match (stage, row) {
        (Stage::Failed, Row::Started { step, fits: true }) => {
            (step == route.handler, Stage::HandlerBegan)
        }
        (Stage::HandlerBegan | Stage::WrapperDone, Row::Started { step, fits: true }) => {
            (wrapped(route) && step == route.work, Stage::WorkBegan)
        }
        (Stage::HandlerBegan, Row::Succeeded { step, fits: true }) => {
            (wrapped(route) && step == route.handler, Stage::WrapperDone)
        }
        (Stage::HandlerBegan, Row::Asked { step, fits: true }) => {
            (!wrapped(route) && step == route.work, Stage::Asking)
        }
        (Stage::HandlerBegan, Row::Timed { step }) => {
            (!wrapped(route) && step == route.work, Stage::Timed)
        }
        (Stage::WorkBegan, Row::Timed { step }) => (step == route.work, Stage::Timed),
        (Stage::WorkBegan | Stage::Timed, Row::Asked { step, fits: true }) => {
            (step == route.work, Stage::Asking)
        }
        (_, Row::Aside) => (true, stage),
        _ => return None,
    };
    if expected { Some(next) } else { None }
}

/// A row counts only right behind the one before it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (before + 1 == after),
))]
pub(super) const fn adjacent(before: u64, after: u64) -> bool {
    match before.checked_add(1) {
        Some(next) => next == after,
        None => false,
    }
}

/// The step that the run goes on with. `stands_there`: the frame still points
/// at the step that failed.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match stage {
        Stage::Failed => if stands_there { Some(route.handler) } else { None },
        Stage::HandlerBegan => Some(route.handler),
        _ => Some(route.work),
    },
))]
pub(super) const fn goes_on_with(route: Route, stage: Stage, stands_there: bool) -> Option<u16> {
    match stage {
        Stage::Failed if !stands_there => None,
        Stage::Failed | Stage::HandlerBegan => Some(route.handler),
        Stage::WrapperDone | Stage::WorkBegan | Stage::Timed | Stage::Asking => Some(route.work),
    }
}
