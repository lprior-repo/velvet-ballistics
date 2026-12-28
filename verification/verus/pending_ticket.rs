#[path = "../../crates/vb_runtime/src/recovery/full/pending/held_kernel.rs"]
mod held_kernel;

use held_kernel::{Held, Row};
use vstd::prelude::*;

verus! {

/// The rows about one action of one step, each schedule with the number of its ticket.
pub enum Entry {
    Scheduled(u64),
    Invalid,
    Resolved,
}

/// The ticket has been out since row `since`, right behind a resolution or the start.
spec fn out_since(rows: Seq<Entry>, since: int, upto: int, ticket: u64) -> bool {
    &&& 0 <= since < upto
    &&& since == 0 || rows[since - 1] is Resolved
    &&& forall|k: int| since <= k < upto ==> #[trigger] rows[k] == Entry::Scheduled(ticket)
}

spec fn is_out(rows: Seq<Entry>, ticket: u64) -> bool {
    exists|since: int| #[trigger] out_since(rows, since, rows.len() as int, ticket)
}

/// A run goes on with a pending action only when its last schedule is still open and every
/// row between that schedule and the resolution before it named the same ticket. A wrong
/// row anywhere refuses the run, however long ago it was written.
fn pending(rows: &[Entry]) -> (out: Option<u64>)
    ensures
        out is Some ==> forall|k: int| 0 <= k < rows@.len() ==> !((#[trigger] rows@[k]) is Invalid),
        out is Some ==> is_out(rows@, out->0),
{
    let mut held = Held::Nothing;
    let mut ticket: u64 = 0;
    let mut i: usize = 0;
    let ghost mut since: int = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            !(held is Refused) ==> forall|k: int| 0 <= k < i ==> !((#[trigger] rows@[k]) is Invalid),
            held is Nothing ==> i == 0 || rows@[i - 1] is Resolved,
            held is Ticket ==> out_since(rows@, since, i as int, ticket),
        decreases rows@.len() - i,
    {
        let ghost before = held;
        let row = match rows[i] {
            Entry::Scheduled(next) => {
                let same = next == ticket;
                Row::Scheduled { same }
            }
            Entry::Invalid => Row::Invalid,
            Entry::Resolved => Row::Resolved,
        };
        held = held_kernel::after(held, row);
        if let (Held::Ticket, Entry::Scheduled(next)) = (held, &rows[i]) {
            proof { if before is Nothing { since = i as int; } }
            ticket = *next;
        }
        i += 1;
    }
    proof {
        assert(i == rows@.len());
        if held is Ticket {
            assert(out_since(rows@, since, rows@.len() as int, ticket));
            assert(forall|k: int| 0 <= k < rows@.len() ==> !((#[trigger] rows@[k]) is Invalid));
        }
    }
    if let Held::Ticket = held {
        assert(is_out(rows@, ticket));
        Some(ticket)
    } else {
        None
    }
}

}
