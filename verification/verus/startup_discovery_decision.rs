#[path = "../../crates/vb_storage/src/journal/startup_discovery/decision.rs"]
mod decision;

use vstd::prelude::*;

verus! {

use decision::classify_startup_run;

pub fn startup_run_decision(has_events: bool, has_admission: bool, is_terminal: bool)
    -> (out: Result<Option<bool>, ()>)
    ensures
        !has_admission ==> out == Ok::<Option<bool>, ()>(None::<bool>),
        has_admission && !has_events ==> out is Err,
        has_admission && has_events ==> out == Ok::<Option<bool>, ()>(Some(!is_terminal)),
{
    classify_startup_run(has_events, has_admission, is_terminal)
}

pub fn charges_live_budget(has_events: bool, is_terminal: bool)
    -> (out: bool)
    ensures
        out == (has_events && !is_terminal),
{
    match classify_startup_run(has_events, true, is_terminal) {
        Ok(Some(live)) => live,
        _ => false,
    }
}

} // verus!
