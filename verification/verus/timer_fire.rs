#[path = "../../crates/vb_runtime/src/shard/helpers/timer_fire.rs"]
mod timer_fire;
#[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"]
mod timer_authority;

use core::cmp::Ordering;
use vstd::prelude::*;

verus! {

pub enum Event {
    /// The run arms a timer with this deadline. It replaces the one before it.
    Arm(u64),
    /// The clock moves on by this much.
    Pass(u64),
    /// A delivery for this generation arrives, early, late or twice.
    Deliver(u64),
    /// The run is answered or cancelled, and its timer goes.
    Disarm,
}

fn compare(a: u64, b: u64) -> (out: Ordering)
    ensures out == (if a < b { Ordering::Less } else if a == b { Ordering::Equal } else { Ordering::Greater }),
{
    if a < b { Ordering::Less } else if a == b { Ordering::Equal } else { Ordering::Greater }
}

/// One run under any order of arming, waiting, deliveries and answers. No
/// arming acts twice, none acts before its own deadline, and a delivery for a
/// timer that was replaced or removed acts on nothing.
fn serve(events: &[Event]) -> (out: (Ghost<Seq<(u64, u64, u64)>>, Ghost<Map<u64, u64>>))
    ensures
        forall|i: int| 0 <= i < out.0@.len() ==> {
            let (generation, deadline, acted_at) = #[trigger] out.0@[i];
            out.1@.contains_key(generation) && out.1@[generation] == deadline && deadline <= acted_at
        },
        forall|i: int, j: int| 0 <= i < j < out.0@.len() ==> (#[trigger] out.0@[i]).0 < (#[trigger] out.0@[j]).0,
{
    let ghost mut acted: Seq<(u64, u64, u64)> = Seq::empty();
    let ghost mut deadlines: Map<u64, u64> = Map::empty();
    let mut armed: Option<(u64, u64)> = None;
    let mut retired: u64 = 0;
    let mut now: u64 = 0;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len(),
            forall|k: int| 0 <= k < acted.len() ==> (#[trigger] acted[k]).0 <= retired
                && deadlines.contains_key(acted[k].0) && deadlines[acted[k].0] == acted[k].1
                && acted[k].1 <= acted[k].2,
            forall|j: int, k: int| 0 <= j < k < acted.len() ==> (#[trigger] acted[j]).0 < (#[trigger] acted[k]).0,
            forall|g: u64| #[trigger] deadlines.contains_key(g) ==>
                g <= retired || (armed matches Some(a) && g <= a.0),
            armed matches Some(a) ==> a.0 > retired && deadlines.contains_key(a.0) && deadlines[a.0] == a.1,
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Arm(deadline) => {
                let current = match armed { Some((generation, _)) => generation, None => 0 };
                if let Some(next) = timer_authority::next_generation(current, retired) {
                    if let Some((generation, _)) = armed {
                        retired = generation;
                    }
                    armed = Some((next, *deadline));
                    proof { deadlines = deadlines.insert(next, *deadline); }
                }
            },
            Event::Pass(span) => { now = now.saturating_add(*span); },
            Event::Deliver(generation) => {
                if let Some((current, deadline)) = armed {
                    let speaks = timer_authority::matches_generation(current, *generation);
                    if timer_fire::may_act(speaks, compare(deadline, now)) {
                        assert(*generation == current);
                        proof { acted = acted.push((current, deadline, now)); }
                        retired = current;
                        armed = None;
                    }
                }
            },
            Event::Disarm => {
                if let Some((generation, _)) = armed {
                    retired = generation;
                    armed = None;
                }
            },
        }
        i += 1;
    }
    (Ghost(acted), Ghost(deadlines))
}

/// The shard's own look at its table and the handler agree: a timer that is
/// found due is never refused for being early, so no due timer stays at the head.
fn a_due_timer_is_not_sent_back(deadline: u64, seen_at: u64, served_at: u64) -> (out: bool)
    requires seen_at <= served_at,
    ensures out,
{
    !timer_fire::is_due(compare(deadline, seen_at)) || timer_fire::may_act(true, compare(deadline, served_at))
}

}
