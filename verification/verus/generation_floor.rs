#[path = "../../crates/vb_runtime/src/shard/generation_floor.rs"]
mod generation_floor;
#[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"]
mod authority;

use vstd::prelude::*;

verus! {

/// What happens on a shard, seen from one run.
pub enum Move {
    /// The run gets a timer with the next generation.
    Schedule,
    /// The low-level interface gives the run a timer with this generation.
    SetByHand(u64),
    /// The timer of the run fires or is cancelled.
    Remove,
    /// A timer of a run without a floor of its own goes.
    OtherRetires(u64),
    /// The table of own floors is full, and those that say nothing go.
    Sweep,
    /// All timers go. The highest generation of the runs without an own floor.
    Clear(u64),
}

#[derive(Clone, Copy)]
pub struct Floors {
    /// The timer that the run has now.
    pub live: Option<u64>,
    pub own: Option<u64>,
    pub shared: u64,
}

spec fn floor(at: Floors) -> int {
    match at.own { Some(own) => if own >= at.shared { own as int } else { at.shared as int }, None => at.shared as int }
}

/// The own floor of a run is never below its live timer.
spec fn sound(at: Floors) -> bool {
    at.own matches Some(own) ==> at.live matches Some(live) ==> live <= own
}

/// The run gets a timer: the one before goes, if it is another.
fn insert(at: Floors, generation: u64) -> (out: Floors)
    requires sound(at),
    ensures
        sound(out), out.live == Some(generation), floor(out) >= floor(at),
        at.live matches Some(old) ==> old != generation ==> old <= floor(out),
        out.own is Some <==> at.own is Some,
{
    let (own, shared) = match at.live {
        Some(old) => if old != generation { generation_floor::retire(at.own, at.shared, old) } else { (at.own, at.shared) },
        None => (at.own, at.shared),
    };
    let own = match own { Some(own) => Some(generation_floor::raise(own, generation)), None => None };
    Floors { live: Some(generation), own, shared }
}

fn step(at: Floors, change: &Move) -> (out: Floors)
    requires sound(at),
    ensures
        sound(out), floor(out) >= floor(at),
        at.live matches Some(old) ==> out.live != at.live ==> old <= floor(out),
{
    match change {
        Move::Schedule => {
            let current = match at.live { Some(live) => live, None => 0 };
            match authority::next_generation(current, generation_floor::of_run(at.own, at.shared)) {
                Some(next) => insert(at, next),
                None => at,
            }
        },
        Move::SetByHand(generation) => {
            let set = insert(at, *generation);
            let before = match set.own { Some(own) => own, None => 0 };
            Floors { own: Some(generation_floor::raise(before, *generation)), ..set }
        },
        Move::Remove => match at.live {
            Some(live) => {
                let (own, shared) = generation_floor::retire(at.own, at.shared, live);
                Floors { live: None, own, shared }
            },
            None => at,
        },
        Move::OtherRetires(generation) => {
            let (_, shared) = generation_floor::retire(None, at.shared, *generation);
            Floors { shared, ..at }
        },
        Move::Sweep => match at.own {
            Some(own) => if generation_floor::still_counts(own, at.shared) { at } else { Floors { own: None, ..at } },
            None => at,
        },
        Move::Clear(others) => {
            let highest = match (at.own, at.live) {
                (None, Some(live)) => generation_floor::raise(live, *others),
                _ => *others,
            };
            Floors { live: None, shared: generation_floor::raise(at.shared, highest), ..at }
        },
    }
}

/// Timers of a run come and go in any order, and so do those of the others.
/// `gone` holds every generation that a timer of the run had and lost. The next
/// timer has a generation above all of them, so none of them can fire for it.
fn serve(moves: &[Move], shared: u64) -> (out: (Option<u64>, Ghost<Seq<u64>>))
    ensures
        out.0 matches Some(next) ==> next > shared
            && forall|k: int| 0 <= k < out.1@.len() ==> next > #[trigger] out.1@[k],
{
    let mut at = Floors { live: None, own: None, shared };
    let ghost mut gone: Seq<u64> = Seq::empty();
    let mut i: usize = 0;
    while i < moves.len()
        invariant
            i <= moves@.len(), sound(at), floor(at) >= shared,
            forall|k: int| 0 <= k < gone.len() ==> #[trigger] gone[k] <= floor(at),
        decreases moves@.len() - i,
    {
        let next = step(at, &moves[i]);
        proof {
            if let Some(old) = at.live {
                if next.live != at.live { gone = gone.push(old); }
            }
        }
        at = next;
        i += 1;
    }
    let current = match at.live { Some(live) => live, None => 0 };
    (authority::next_generation(current, generation_floor::of_run(at.own, at.shared)), Ghost(gone))
}

/// A timer that went is refused when a later one of the run has its place.
fn late_fire(moves: &[Move], shared: u64, k: Ghost<int>, captured: u64) -> (fires: bool)
    ensures true,
{
    let (next, gone) = serve(moves, shared);
    match next {
        Some(next) => {
            let fires = authority::matches_generation(next, captured);
            assert(0 <= k@ < gone@.len() && gone@[k@] == captured ==> !fires);
            fires
        },
        None => false,
    }
}

}
