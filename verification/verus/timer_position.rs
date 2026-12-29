#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/timer_position.rs"]
mod timer_position;

use timer_position::Place;
use vstd::prelude::*;

verus! {

/// The same checkpoint cannot belong to two distinct schedule sequences.
fn unique_sequence(place: Place, prior: u64, first: u64, second: u64, next: u16) -> (both: bool)
    ensures both ==> first == second && prior < u64::MAX,
{
    timer_position::bound(place, place, place, prior, first, Some(next), next)
        && timer_position::bound(place, place, place, prior, second, Some(next), next)
}

}
