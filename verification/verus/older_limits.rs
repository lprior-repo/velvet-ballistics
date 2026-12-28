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

/// Reading a raised record again changes nothing.
fn raising_twice_is_raising_once(recorded: u32, same_for_all: u32, required: u32) -> (out: (u32, u32))
    ensures
        out.0 == out.1,
{
    let once = older_limits::steps(recorded, same_for_all, required);
    (once, older_limits::steps(once, same_for_all, required))
}

}
