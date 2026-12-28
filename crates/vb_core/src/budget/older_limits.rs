#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a run may issue: action tickets, and one cost unit for each attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct ActionLimits {
    pub(super) tickets: u32,
    pub(super) cost: u64,
}

/// The limits of a plan with loops: what its passes may issue, cut at the ceiling. Actions
/// that pass the ceiling when each counts once keep that count, which refuses the plan.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.tickets >= once.tickets && out.cost >= once.cost,
    out.tickets <= ceiling.tickets <==> once.tickets <= ceiling.tickets,
    out.cost <= ceiling.cost <==> once.cost <= ceiling.cost,
    out.tickets >= passes.tickets || out.tickets >= ceiling.tickets,
    out.cost >= passes.cost || out.cost >= ceiling.cost,
    out.tickets == once.tickets || out.tickets <= passes.tickets,
    out.cost == once.cost || out.cost <= passes.cost,
))]
pub(super) const fn held(
    once: ActionLimits,
    passes: ActionLimits,
    ceiling: ActionLimits,
) -> ActionLimits {
    let tickets = if passes.tickets < ceiling.tickets {
        passes.tickets
    } else {
        ceiling.tickets
    };
    let cost = if passes.cost < ceiling.cost {
        passes.cost
    } else {
        ceiling.cost
    };
    ActionLimits {
        tickets: if tickets > once.tickets {
            tickets
        } else {
            once.tickets
        },
        cost: if cost > once.cost { cost } else { once.cost },
    }
}

/// The limits a run is held to. Older releases counted an action in a loop once, so a record
/// with exactly that count gets what the plan needs. Any other record stands as written.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == recorded || (recorded == counted_once && out == required),
    out.tickets >= recorded.tickets && out.cost >= recorded.cost,
    recorded == counted_once && counted_once.tickets <= required.tickets
        && counted_once.cost <= required.cost
        ==> out.tickets >= required.tickets && out.cost >= required.cost,
))]
pub(super) const fn actions(
    recorded: ActionLimits,
    counted_once: ActionLimits,
    required: ActionLimits,
) -> ActionLimits {
    if recorded.tickets == counted_once.tickets
        && recorded.cost == counted_once.cost
        && recorded.tickets <= required.tickets
        && recorded.cost <= required.cost
    {
        required
    } else {
        recorded
    }
}

/// The step cap a run is held to. Older releases gave every plan the same cap.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out >= recorded,
    out == recorded || (recorded == same_for_all && out == required),
    recorded == same_for_all ==> out >= required,
))]
pub(super) const fn steps(recorded: u32, same_for_all: u32, required: u32) -> u32 {
    if recorded == same_for_all && recorded < required {
        required
    } else {
        recorded
    }
}
