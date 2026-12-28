#[path = "../../crates/vb_runtime/src/shard/helpers/run_place.rs"]
mod run_place;

use run_place::Places;
use vstd::prelude::*;

verus! {

pub enum Event {
    /// Somebody submits or recovers the run; `anew` is a recovery, which may
    /// take a number whose earlier life has ended.
    Start { anew: bool },
    TakeOut,
    PutBack,
    End,
    /// The drive failed; what the run holds is given back unless it is owned.
    GiveBack,
}

/// One run number under any events. The number is charged once for each life
/// and never while an earlier life is still owned, and its charge is given back
/// only when no table has the run.
fn live(events: &[Event]) -> (out: (u64, u64))
    requires events@.len() < u64::MAX,
    ensures out.1 <= out.0 <= out.1 + 1,
{
    let mut places = Places { held: false, out: false, tracked: false, ended: false };
    let mut charged = false;
    let mut lives: u64 = 0;
    let mut given_back: u64 = 0;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len() < u64::MAX, lives <= i, given_back <= i,
            lives == given_back + if charged { 1int } else { 0 },
            places.held || places.out || places.tracked ==> charged,
            places.held ==> places.tracked, places.out ==> places.tracked,
            !(places.held && places.out),
            places.tracked ==> !places.ended,
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Start { anew } => {
                let free = if *anew { !run_place::is_live(places) } else { run_place::is_free(places) };
                if free && !charged {
                    charged = true;
                    lives += 1;
                    places = Places { held: true, out: false, tracked: true, ended: false };
                }
            },
            Event::TakeOut => {
                if places.held { places = Places { held: false, out: true, ..places }; }
            },
            Event::PutBack => {
                if places.out { places = Places { held: true, out: false, ..places }; }
            },
            Event::End => {
                if run_place::is_live(places) {
                    places = Places { held: false, out: false, tracked: false, ended: true };
                    charged = false;
                    given_back += 1;
                }
            },
            Event::GiveBack => {
                if !run_place::is_live(places) && charged {
                    charged = false;
                    given_back += 1;
                }
            },
        }
        i += 1;
    }
    (lives, given_back)
}

/// `position` in production: a request reaches the shard that has the run.
fn route(shards: &[(bool, bool)]) -> (out: Option<usize>)
    ensures
        out matches Some(at) ==> at < shards@.len() && (shards@[at as int].0 || shards@[at as int].1),
        out is None ==> forall|i: int| 0 <= i < shards@.len()
            ==> !(#[trigger] shards@[i]).0 && !shards@[i].1,
{
    let mut i: usize = 0;
    while i < shards.len()
        invariant
            i <= shards@.len(),
            forall|k: int| 0 <= k < i ==> !(#[trigger] shards@[k]).0 && !shards@[k].1,
        decreases shards@.len() - i,
    {
        let (held, ended) = shards[i];
        if run_place::belongs_here(held, ended) {
            return Some(i);
        }
        i += 1;
    }
    None
}

}
