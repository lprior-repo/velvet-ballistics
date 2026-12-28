#[path = "../../crates/vb_ipc/src/server/answer_ticket.rs"]
mod answer_ticket;

use vstd::prelude::*;
use answer_ticket::Target;
verus! {

/// No two distinct valid wire tickets can designate the same target,
/// even at the step/slot boundary. Invalid tickets never alias valid ones.
fn no_alias(left: u64, right: u64) -> (pair: (Option<Target>, Option<Target>))
    ensures (pair.0 == pair.1) == (left == right || (left >= 131072 && right >= 131072)),
{
    (answer_ticket::decode(left), answer_ticket::decode(right))
}
}
