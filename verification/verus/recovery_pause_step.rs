#[path = "../../crates/vb_runtime/src/recovery/full/boundary/pause_step.rs"]
mod pause_step;

use pause_step::{Pause, matches_step};
use vstd::prelude::*;

verus! {

fn exclusive(actual: Option<Pause>, step: u16) -> (out: (bool, bool, bool, bool))
    ensures
        out.0 == (actual == Some(Pause::OpenAsk(step))),
        out.1 == (actual == Some(Pause::OpenWaitEvent(step))),
        out.2 == (actual == Some(Pause::WaitingTimer(step))),
        out.3 == (actual == Some(Pause::TimedAsk(step))),
        out.0 ==> !(out.1 || out.2 || out.3),
        out.1 ==> !(out.2 || out.3),
        out.2 ==> !out.3,
{
    (matches_step(actual, Pause::OpenAsk(step)),
     matches_step(actual, Pause::OpenWaitEvent(step)),
     matches_step(actual, Pause::WaitingTimer(step)),
     matches_step(actual, Pause::TimedAsk(step)))
}

} // verus!
