#[path = "../../crates/vb_runtime/src/shard/helpers/call_mode.rs"]
mod call_mode;

use call_mode::CallMode;
use vstd::prelude::*;

verus! {

pub enum Event {
    /// The run is driven to its next call.
    Schedule,
    /// A worker asks to make the call that waits.
    Make { remaining: usize },
    /// The call completes, or fails and is tried again or not, and then at once
    /// or after a wait.
    Settle { tried_again: bool, after_wait: bool },
    Restart,
}

/// The outside calls of a run under any events. A call that waited at the last
/// restart is barred, and so are the tries that follow it: none of them is made.
/// With a free completion slot every other waiting call is let through.
/// Backpressure leaves the mode and waiting call unchanged for retry.
fn serve(events: &[Event]) -> (out: bool)
    ensures out,
{
    let mut mode = CallMode::Make;
    let mut waits = false;
    let mut barred = false;
    let mut held = true;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len(), held,
            barred <==> mode is LookUp,
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Schedule => { if !waits { waits = true; } },
            Event::Make { remaining } => {
                if waits {
                    held = held && call_mode::may_make(mode) == !barred;
                    let dispatch = call_mode::may_make(mode)
                        && call_mode::completion_fits(*remaining);
                    held = held && (dispatch == (!barred && *remaining != 0));
                }
            },
            Event::Settle { tried_again, after_wait } => {
                if waits {
                    mode = call_mode::after_settled(mode, *tried_again);
                    barred = barred && *tried_again;
                    waits = *tried_again && !*after_wait;
                }
            },
            Event::Restart => {
                mode = call_mode::after_restart(waits);
                barred = waits;
            },
        }
        i += 1;
    }
    held
}

}
