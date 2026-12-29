#[path = "../../crates/vb_storage/src/recovery/invocation_kernel.rs"]
mod invocation;

use invocation::{Look, Row, Schedule, Search, Start};
use vstd::prelude::*;

verus! {

spec fn is_end(row: Row) -> bool {
    row is Ended
}

/// The first start after `at`.
spec fn follows(rows: Seq<Row>, at: int, next: int) -> bool {
    at < next < rows.len() && rows[next] is Started
        && forall|k: int| at < k < next ==> !(#[trigger] rows[k] is Started)
}

/// Row `at` is the control of a loop around `step`, and the loop went back to
/// its body in the same run attempt.
spec fn goes_round(rows: Seq<Row>, at: int, next: int, step: u16, run_attempt: u16) -> bool {
    rows[at] matches Row::LoopControl { body, control } && body <= step < control
        && follows(rows, at, next)
        && rows[next] == (Row::Started { step: body, run_attempt })
}

spec fn round_after(rows: Seq<Row>, from: int, step: u16, run_attempt: u16) -> bool {
    exists|at: int, next: int| from <= at < next < rows.len()
        && #[trigger] goes_round(rows, at, next, step, run_attempt)
}

spec fn search_is_exact(rows: Seq<Row>, from: int, search: Search, step: u16, run_attempt: u16) -> bool {
    &&& search.crossed == round_after(rows, from, step, run_attempt)
    &&& search.next_start is None ==> forall|k: int| from <= k < rows.len() ==> !(#[trigger] rows[k] is Started)
    &&& search.next_start matches Some((started, attempt)) ==> exists|next: int|
        #[trigger] follows(rows, from - 1, next)
            && rows[next] == (Row::Started { step: started, run_attempt: attempt })
}

/// The answer to "may this step's action be issued again?" over a whole
/// history. It is yes exactly when the newest end of the action is the end of
/// the scheduled ticket, and a loop around the step started a new round after it.
fn crossed_loop(rows: &[Row], step: u16, run_attempt: u16) -> (crossed: bool)
    ensures
        crossed == exists|end: int| 0 <= end < rows@.len()
            && #[trigger] rows@[end] == (Row::Ended { same_ticket: true })
            && (forall|k: int| end < k < rows@.len() ==> !is_end(#[trigger] rows@[k]))
            && round_after(rows@, end + 1, step, run_attempt),
{
    let mut search = Search { crossed: false, next_start: None };
    let mut at = rows.len();
    while at > 0
        invariant
            at <= rows@.len(),
            search_is_exact(rows@, at as int, search, step, run_attempt),
            forall|k: int| at <= k < rows@.len() ==> !is_end(#[trigger] rows@[k]),
        decreases at,
    {
        let row = rows[at - 1];
        let ghost before = search;
        match invocation::look_back(search, row, step, run_attempt) {
            Look::Decided(answer) => {
                assert(is_end(rows@[at - 1]));
                return answer;
            },
            Look::Further(next) => {
                proof {
                    one_row_back(rows@, at as int, before, next, step, run_attempt);
                }
                search = next;
            },
        }
        at -= 1;
    }
    false
}

proof fn one_row_back(rows: Seq<Row>, at: int, old: Search, new: Search, step: u16, run_attempt: u16)
    requires
        0 < at <= rows.len(),
        !is_end(rows[at - 1]),
        search_is_exact(rows, at, old, step, run_attempt),
        new == match rows[at - 1] {
            Row::Started { step: s, run_attempt: a } => Search { crossed: old.crossed, next_start: Some((s, a)) },
            Row::LoopControl { body, control } => Search {
                crossed: old.crossed || (old.next_start == Some((body, run_attempt)) && body <= step && step < control),
                next_start: old.next_start },
            _ => old,
        },
    ensures
        search_is_exact(rows, at - 1, new, step, run_attempt),
{
    let row = rows[at - 1];
    // Which start follows the row before this one.
    if row is Started {
        assert(follows(rows, (at - 1) - 1, at - 1));
    } else if old.next_start is Some {
        let found = old.next_start->0;
        let next = choose|next: int| #[trigger] follows(rows, at - 1, next)
            && rows[next] == (Row::Started { step: found.0, run_attempt: found.1 });
        assert(rows[next] == (Row::Started { step: found.0, run_attempt: found.1 }));
        assert(follows(rows, (at - 1) - 1, next));
        if row matches Row::LoopControl { body, control } && body <= step < control
            && old.next_start == Some((body, run_attempt)) {
            assert(goes_round(rows, at - 1, next, step, run_attempt));
            assert(round_after(rows, at - 1, step, run_attempt));
        }
        assert forall|m: int| #[trigger] goes_round(rows, at - 1, m, step, run_attempt) implies m == next by {
            assert(follows(rows, at - 1, m));
            if m < next { assert(!(rows[m] is Started)); }
            if next < m { assert(!(rows[next] is Started)); }
        }
    } else {
        assert(old.next_start is None);
        assert forall|m: int| !#[trigger] goes_round(rows, at - 1, m, step, run_attempt) by {
            if goes_round(rows, at - 1, m, step, run_attempt) {
                assert(rows[m] is Started);
            }
        }
    }
    if round_after(rows, at, step, run_attempt) {
        let (a, n) = choose|a: int, n: int| at <= a < n < rows.len() && #[trigger] goes_round(rows, a, n, step, run_attempt);
        assert(goes_round(rows, a, n, step, run_attempt));
        assert(round_after(rows, at - 1, step, run_attempt));
    }
    if round_after(rows, at - 1, step, run_attempt) {
        let (a, n) = choose|a: int, n: int| at - 1 <= a < n < rows.len() && #[trigger] goes_round(rows, a, n, step, run_attempt);
        if a >= at {
            assert(round_after(rows, at, step, run_attempt));
        } else {
            assert(goes_round(rows, at - 1, n, step, run_attempt));
        }
    }
}

struct Last {
    failed: bool,
    completed: bool,
    retry_owed: bool,
    completed_this_ticket: bool,
}

/// Loop reissue within one attempt. A second dispatch
/// never overtakes an unfinished one or an owed retry, never reuses a sequence
/// number, and never leaves the run attempt.
fn issued_again(
    last: Last,
    start: Start,
    row: u64,
    offered: Schedule,
    old: Schedule,
    same_payload: bool,
    dispatched: bool,
    history: &[Row],
) -> (again: bool)
    ensures
        again ==> !last.failed ==> last.completed_this_ticket,
        again ==> last.failed ==> !last.completed && !last.retry_owed,
        again ==> offered.sequence > old.sequence && offered.run == old.run
            && offered.run_attempt == old.run_attempt && (offered.attempt == 1 || offered.attempt == old.attempt),
        again ==> offered.attempt >= 1 && offered.step == start.step && row == start.row + 1,
        again ==> same_payload && dispatched,
        again ==> exists|end: int| 0 <= end < history@.len()
            && #[trigger] history@[end] == (Row::Ended { same_ticket: true }),
{
    invocation::may_issue_again(
        invocation::settled(last.failed, last.completed, last.retry_owed, last.completed_this_ticket),
        invocation::continues(start, row, offered, old, same_payload),
        invocation::dispatches(dispatched, dispatched, dispatched, dispatched),
        crossed_loop(history, old.step, old.run_attempt),
    )
}

/// Unlike a loop, an operator reset needs a failed ticket and the next epoch.
/// It still cannot overtake an owed retry, change payload, or repeat a sequence.
fn reissued_after_failure(
    last: Last, start: Start, row: u64, offered: Schedule, old: Schedule,
    same_payload: bool, dispatched: bool,
) -> (again: bool)
    ensures
        again ==> last.failed && !last.completed && !last.retry_owed,
        again ==> offered.sequence > old.sequence && offered.run == old.run,
        again ==> offered.run_attempt == old.run_attempt + 1 && offered.attempt == 1,
        again ==> offered.step == old.step && offered.step == start.step && row == start.row + 1,
        again ==> same_payload && dispatched && offered.capacity == old.capacity,
{
    let reset = invocation::operator_reset(start, row, offered, old, same_payload, last.failed);
    invocation::may_issue_again(
        invocation::settled(last.failed, last.completed, last.retry_owed, last.completed_this_ticket),
        reset,
        invocation::dispatches(dispatched, dispatched, dispatched, dispatched),
        reset,
    )
}

/// The two scalar acceptance paths together. An unchanged call sequence can
/// only move backwards under an exhausted post-checkpoint reset. A retained
/// higher attempt at that same sequence remains readable in older journals.
fn scalar_reissue(
    epoch: u16, offered: Schedule, last: u16, call: u64, executed: u64,
) -> (accepted: bool)
    ensures
        accepted && offered.attempt < last ==> offered.attempt == 1,
        accepted && offered.attempt < last ==> (
            (offered.sequence > call && offered.sequence == executed)
            || (epoch > 1 && epoch == offered.run_attempt && offered.sequence == call
                && last == offered.capacity)),
        last > 0 && offered.attempt == last ==> accepted,
        epoch > 1 && epoch == offered.run_attempt && offered.sequence == call
            && last == offered.capacity && last > 0 && offered.attempt == 1 ==> accepted,
{
    let new_call = offered.sequence > call && offered.sequence == executed;
    invocation::attempt_follows(last, offered.attempt, new_call)
        || invocation::scalar_reset(epoch, offered, last, call)
}

/// One step of a run, ticket by ticket, as the full replay judges it: the sequence number and
/// the attempt of each. A ticket that no retry was selected for begins a call at its first
/// attempt or goes on at the last one, and only a later sequence number can take the count back.
fn calls_of_a_step(tickets: &[(u64, u16)]) -> (taken: bool)
    ensures
        taken ==> forall|i: int| 0 <= i < tickets@.len() ==> #[trigger] tickets@[i].1 >= 1,
        taken ==> forall|i: int| 0 < i < tickets@.len() && #[trigger] tickets@[i].1 < tickets@[i - 1].1
            ==> tickets@[i].1 == 1 && tickets@[i].0 > tickets@[i - 1].0,
        // What this release writes and what an older one wrote.
        (forall|i: int| 0 <= i < tickets@.len() ==> #[trigger] tickets@[i].1 == 1)
            && (forall|i: int| 0 < i < tickets@.len() ==> tickets@[i - 1].0 < #[trigger] tickets@[i].0) ==> taken,
{
    let mut last: (u64, u16) = (0, 0);
    let mut at: usize = 0;
    while at < tickets.len()
        invariant
            at <= tickets@.len(),
            at == 0 ==> last == (0u64, 0u16),
            at > 0 ==> last == tickets@[at - 1],
            forall|i: int| 0 <= i < at ==> #[trigger] tickets@[i].1 >= 1,
            forall|i: int| 0 < i < at && #[trigger] tickets@[i].1 < tickets@[i - 1].1
                ==> tickets@[i].1 == 1 && tickets@[i].0 > tickets@[i - 1].0,
        decreases tickets@.len() - at,
    {
        let (sequence, attempt) = tickets[at];
        if !invocation::attempt_follows(last.1, attempt, sequence > last.0) {
            return false;
        }
        last = (sequence, attempt);
        at += 1;
    }
    true
}

}
