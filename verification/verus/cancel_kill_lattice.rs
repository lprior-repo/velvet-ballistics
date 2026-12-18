#[path = "../../crates/vb_runtime/src/shard/lifecycle/terminal.rs"]
mod terminal;

use terminal::{Batch, Decision};
use vstd::prelude::*;

verus! {

exec fn single_winner(live: bool, retained: bool, commit: bool) -> (out: (bool, bool))
    requires
        !(live && retained),
    ensures
        out.0 == (live && commit),
        out.1 == (live && !commit),
        !(out.0 && out.1),
{
    let won = match terminal::decide(live, retained) {
        Decision::Commit => commit,
        _ => false,
    };
    let again = terminal::decide(live && !won, retained || won);
    (won, matches!(again, Decision::Commit))
}

exec fn terminal_rows<E>(pending: Option<(bool, E)>, last: E) -> (out: Batch<E>)
    ensures
        match out {
            Batch::Single(event) => pending.is_none() && event == last,
            Batch::Pair(first, event) => pending == Some((true, first)) && event == last,
            Batch::Foreign => pending.is_some() && !pending.unwrap().0,
        },
{
    terminal::batch(pending, last)
}

} // verus!
