#[path = "../../crates/vb_core/src/budget/older_limits.rs"]
mod older_limits;

use vstd::prelude::*;

verus! {

/// A run admitted by any release may do all that its plan needs: this release writes the
/// needs of the plan, an older one wrote one ticket for each action step.
fn a_healthy_record_covers_the_plan(
    recorded: older_limits::ActionLimits,
    counted_once: older_limits::ActionLimits,
    required: older_limits::ActionLimits,
) -> (out: older_limits::ActionLimits)
    requires
        recorded == required || recorded == counted_once,
        counted_once.tickets <= required.tickets,
        counted_once.cost <= required.cost,
    ensures
        out.tickets >= required.tickets,
        out.cost >= required.cost,
{
    older_limits::actions(recorded, counted_once, required)
}

/// A record that no release wrote is never raised, so recovery still refuses it.
fn a_foreign_record_stands(
    recorded: older_limits::ActionLimits,
    counted_once: older_limits::ActionLimits,
    required: older_limits::ActionLimits,
) -> (out: older_limits::ActionLimits)
    requires
        recorded != counted_once,
    ensures
        out == recorded,
{
    older_limits::actions(recorded, counted_once, required)
}

/// A plan that passed with its actions counted once still passes with every pass counted, and
/// a run that an older release admitted is held to the same limits as a new one: to what the
/// passes need, or to the ceiling.
fn an_older_run_is_held_like_a_new_one(
    once: older_limits::ActionLimits,
    passes: older_limits::ActionLimits,
    ceiling: older_limits::ActionLimits,
) -> (out: (older_limits::ActionLimits, older_limits::ActionLimits))
    requires
        once.tickets <= ceiling.tickets,
        once.cost <= ceiling.cost,
    ensures
        out.0 == out.1,
        out.0.tickets <= ceiling.tickets,
        out.0.cost <= ceiling.cost,
        passes.tickets <= ceiling.tickets ==> out.0.tickets >= passes.tickets,
        passes.cost <= ceiling.cost ==> out.0.cost >= passes.cost,
        passes.tickets > ceiling.tickets ==> out.0.tickets == ceiling.tickets,
        passes.cost > ceiling.cost ==> out.0.cost == ceiling.cost,
{
    let new = older_limits::held(once, passes, ceiling);
    (older_limits::actions(once, once, new), new)
}

/// Reading a raised record again changes nothing.
fn raising_twice_is_raising_once(recorded: u32, same_for_all: u32, required: u32) -> (out: (u32, u32))
    ensures
        out.0 == out.1,
{
    let once = older_limits::steps(recorded, same_for_all, required);
    (once, older_limits::steps(once, same_for_all, required))
}

}
