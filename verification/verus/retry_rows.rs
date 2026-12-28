#[path = "../../crates/vb_storage/src/recovery/complete_scalar/retry_rows.rs"]
mod retry_rows;

use retry_rows::{End, Follower, Held, Next, Outcome, Row};
use vstd::prelude::*;

verus! {

/// How many rows behind a failure a reader that sees them all looks at.
spec fn looked_at(rows: Seq<Row>) -> int {
    if rows.len() == 0 { 0 }
    else if rows[0] is Timer { 4 }
    else if rows[0] is Start { 2 }
    else { 1 }
}

/// Rows that come one by one are decided on the same row on which a reader of the whole
/// journal would have decided, never earlier and never later. While they are not, the
/// journal is cut inside the retry, or it ends on the open timer. So where the journal was
/// cut into two parts makes no difference.
fn decided_at(rows: &[Row]) -> (out: Option<usize>)
    ensures
        out matches Some(at) ==> at < rows@.len() && at + 1 == looked_at(rows@),
        out is None ==> rows@.len() < looked_at(rows@) || rows@.len() == 0,
{
    let mut held = Held::Nothing;
    let mut at: usize = 0;
    while at < rows.len()
        invariant
            at <= rows@.len(),
            at > 0 ==> at < looked_at(rows@),
            held == held_after(rows@, at as int),
        decreases rows@.len() - at,
    {
        match retry_rows::after(held, rows[at]) {
            Next::Decide => return Some(at),
            Next::Wait(next) => held = next,
        }
        at += 1;
    }
    None
}

spec fn held_after(rows: Seq<Row>, at: int) -> Held {
    if at == 0 { Held::Nothing }
    else if rows[0] is Start { Held::Start }
    else if at == 1 { Held::Timer }
    else if at == 2 { Held::TimerAndOne }
    else { Held::TimerAndTwo }
}

/// The run waits for a timer exactly when that timer is the last row, and a journal that
/// ends inside a retry is never taken for one that gave up.
fn ends(rows: &[Row]) -> (out: Option<End>)
    ensures
        out == Some(End::TimerOpen) <==> rows@.len() == 1 && rows@[0] is Timer,
        out == Some(End::NoRetry) <==> rows@.len() == 0,
        out is None <==> rows@.len() > 0 && rows@.len() >= looked_at(rows@),
{
    let mut held = Held::Nothing;
    let mut at: usize = 0;
    while at < rows.len()
        invariant
            at <= rows@.len(),
            at > 0 ==> at < looked_at(rows@),
            held == held_after(rows@, at as int),
        decreases rows@.len() - at,
    {
        match retry_rows::after(held, rows[at]) {
            Next::Decide => return None,
            Next::Wait(next) => held = next,
        }
        at += 1;
    }
    Some(retry_rows::at_end(held))
}

/// Rows that come one by one settle a last failure exactly as the first row that moves the
/// run does, however many bystanders stand before it.
fn settles(rows: &[Follower]) -> (out: Outcome)
    ensures
        out is Owed <==> forall|k: int| 0 <= k < rows@.len() ==> (#[trigger] rows@[k]) is Bystander,
        !(out is Owed) ==> exists|k: int| 0 <= k < rows@.len()
            && !((#[trigger] rows@[k]) is Bystander)
            && (forall|j: int| 0 <= j < k ==> (#[trigger] rows@[j]) is Bystander)
            && (out is Settled <==> rows@[k] == (Follower::RunFailed { same_attempt: true })
                || rows@[k] == (Follower::Started { same_attempt: true, handler: true })),
{
    let mut at: usize = 0;
    while at < rows.len()
        invariant
            at <= rows@.len(),
            forall|k: int| 0 <= k < at ==> (#[trigger] rows@[k]) is Bystander,
        decreases rows@.len() - at,
    {
        match retry_rows::outcome(rows[at]) {
            Outcome::Owed => {}
            settled => return settled,
        }
        at += 1;
    }
    Outcome::Owed
}

/// A journal that ends right behind a last failure is not taken for a run that failed.
fn cut_behind_a_failure(has_handler: bool, no_retry_left: bool) -> (out: bool)
    ensures out ==> has_handler && no_retry_left,
{
    match retry_rows::outcome_at_end(has_handler, no_retry_left) {
        Outcome::Settled => true,
        _ => false,
    }
}

}
