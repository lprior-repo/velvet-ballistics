#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where the journal stands with the step it named last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Stage {
    Ready,
    Started,
    Action,
    Asking,
    Answered,
    Waiting,
    /// A wait without a deadline has no row of its own when it begins.
    OpenWait,
    /// A step failed by itself, and the handler named here comes next.
    Routed,
}

/// `step` says nothing while the stage is `Ready`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct At {
    pub(super) stage: Stage,
    pub(super) step: u16,
}

/// What the plan says about a step.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Kind {
    /// Charges one unit when it succeeds and never suspends.
    Unit,
    Action,
    Ask,
    Wait,
    OpenWait,
    Unproven,
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Row {
    Neutral,
    RetryTimer,
    Started(Kind),
    Succeeded(Kind),
    /// The ticket is for the planned action and carries the charge so far.
    Dispatched(bool),
    /// The ticket is the dispatched one.
    Completed(bool),
    ActionFailed(bool),
    Asked(Kind),
    Answered,
    AskTimedOut,
    WaitScheduled(Kind),
    WaitResolved(Kind),
    /// The handler that the plan names for a step that fails by itself.
    Failed(Option<u16>),
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Charge {
    Keep,
    One,
    /// A question that timed out is asked again, so its charge goes back.
    Back,
}

/// Where a step stands once its start is written.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match kind {
        Kind::OpenWait => Some(Stage::OpenWait),
        Kind::Unproven => None,
        _ => Some(Stage::Started),
    },
))]
pub(super) const fn begun(kind: Kind) -> Option<Stage> {
    match kind {
        Kind::OpenWait => Some(Stage::OpenWait),
        Kind::Unproven => None,
        Kind::Unit | Kind::Action | Kind::Ask | Kind::Wait => Some(Stage::Started),
    }
}

/// The stage after a row about a step that began, and what the row costs. A
/// wait costs its unit where it is entered, never where it is resolved.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match (stage, row) {
        (Stage::Started, Row::WaitResolved(Kind::Action)) => Some((Stage::Started, Charge::Keep)),
        (Stage::Started, Row::Dispatched(true)) => Some((Stage::Action, Charge::Keep)),
        (Stage::Started, Row::Asked(Kind::Ask)) => Some((Stage::Asking, Charge::One)),
        (Stage::Started, Row::WaitScheduled(Kind::Wait)) => Some((Stage::Waiting, Charge::One)),
        (Stage::Started, Row::Succeeded(Kind::Unit)) => Some((Stage::Ready, Charge::One)),
        (Stage::Action, Row::Succeeded(_)) => Some((Stage::Ready, Charge::One)),
        (Stage::Action, Row::Completed(true)) => Some((Stage::Ready, Charge::One)),
        (Stage::Action, Row::ActionFailed(true)) => Some((Stage::Ready, Charge::Keep)),
        (Stage::Asking, Row::Answered) => Some((Stage::Answered, Charge::Keep)),
        (Stage::Asking, Row::AskTimedOut) => Some((Stage::Ready, Charge::Back)),
        (Stage::Answered, Row::Succeeded(_)) => Some((Stage::Ready, Charge::Keep)),
        (Stage::Waiting, Row::WaitResolved(_)) => Some((Stage::Ready, Charge::Keep)),
        (Stage::OpenWait, Row::WaitResolved(_)) => Some((Stage::Ready, Charge::One)),
        _ => None,
    },
))]
pub(super) const fn went_on(stage: Stage, row: Row) -> Option<(Stage, Charge)> {
    match (stage, row) {
        (Stage::Started, Row::WaitResolved(Kind::Action)) => Some((Stage::Started, Charge::Keep)),
        (Stage::Started, Row::Dispatched(true)) => Some((Stage::Action, Charge::Keep)),
        (Stage::Started, Row::Asked(Kind::Ask)) => Some((Stage::Asking, Charge::One)),
        (Stage::Started, Row::WaitScheduled(Kind::Wait)) => Some((Stage::Waiting, Charge::One)),
        (Stage::Asking, Row::Answered) => Some((Stage::Answered, Charge::Keep)),
        (Stage::Asking, Row::AskTimedOut) => Some((Stage::Ready, Charge::Back)),
        (Stage::Started, Row::Succeeded(Kind::Unit))
        | (Stage::Action, Row::Succeeded(_) | Row::Completed(true))
        | (Stage::OpenWait, Row::WaitResolved(_)) => Some((Stage::Ready, Charge::One)),
        (Stage::Action, Row::ActionFailed(true))
        | (Stage::Answered, Row::Succeeded(_))
        | (Stage::Waiting, Row::WaitResolved(_)) => Some((Stage::Ready, Charge::Keep)),
        _ => None,
    }
}

/// The journal after a row about `step`, or nothing when the engine cannot
/// have written the row here.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    row is Neutral ==> out == Some((at, Charge::Keep)),
    row is RetryTimer ==> out == (if at.stage is Ready { Some((at, Charge::Keep)) } else { None }),
    row matches Row::Started(kind) ==> out == (
        if (at.stage is Ready || (at.stage is Routed && at.step == step)) && !(kind is Unproven) {
            Some((At { stage: if kind is OpenWait { Stage::OpenWait } else { Stage::Started }, step }, Charge::Keep))
        } else { None }),
    row matches Row::Failed(handler) ==> out == (
        if (at.stage is Started || at.stage is OpenWait) && at.step == step && handler is Some {
            Some((At { stage: Stage::Routed, step: handler->0 }, Charge::One))
        } else { None }),
    !(row is Neutral || row is RetryTimer || row is Started || row is Failed) ==> (out matches Some((next, charge))
        ==> at.step == step && next.step == step && went_on.ensures((at.stage, row), Some((next.stage, charge)))),
    !(row is Neutral || row is RetryTimer || row is Started || row is Failed) && out is None
        ==> at.step != step || went_on.ensures((at.stage, row), None),
))]
pub(super) fn after(at: At, step: u16, row: Row) -> Option<(At, Charge)> {
    let (stage, charge) = match (at.stage, row) {
        (_, Row::Neutral) | (Stage::Ready, Row::RetryTimer) => return Some((at, Charge::Keep)),
        (Stage::Ready, Row::Started(kind)) => (begun(kind)?, Charge::Keep),
        _ if at.step != step => return None,
        (Stage::Routed, Row::Started(kind)) => (begun(kind)?, Charge::Keep),
        (Stage::Started | Stage::OpenWait, Row::Failed(Some(step))) => {
            let stage = Stage::Routed;
            return Some((At { stage, step }, Charge::One));
        }
        (stage, row) => went_on(stage, row)?,
    };
    Some((At { stage, step }, charge))
}

/// The executed count after a row, or nothing when no engine can count so.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match charge {
        Charge::Keep => Some(executed),
        Charge::One => if executed < u64::MAX { Some((executed + 1) as u64) } else { None },
        Charge::Back => if executed > 0 { Some((executed - 1) as u64) } else { None },
    },
))]
pub(super) const fn count(executed: u64, charge: Charge) -> Option<u64> {
    match charge {
        Charge::Keep => Some(executed),
        Charge::One => executed.checked_add(1),
        Charge::Back => executed.checked_sub(1),
    }
}

/// The executed count of a frame that is rebuilt where the journal ends, or
/// nothing when the end lies between the parts of one step. `handler_next`: the
/// step that just began is the handler of the action failure before it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match stage {
        Stage::OpenWait => if executed < u64::MAX { Some((executed + 1) as u64) } else { None },
        Stage::Started => if handler_next { Some(executed) } else { None },
        Stage::Answered => None,
        Stage::Routed => None,
        _ => Some(executed),
    },
))]
pub(super) const fn at_cut(stage: Stage, executed: u64, handler_next: bool) -> Option<u64> {
    match stage {
        Stage::OpenWait => executed.checked_add(1),
        Stage::Started if !handler_next => None,
        Stage::Answered | Stage::Routed => None,
        Stage::Ready | Stage::Started | Stage::Action | Stage::Asking | Stage::Waiting => {
            Some(executed)
        }
    }
}
