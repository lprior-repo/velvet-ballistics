#[path = "../../crates/vb_storage/src/recovery/run_attempt_kernel.rs"]
mod run_attempt_kernel;

use run_attempt_kernel::{Attempt, Phase, Rewound};
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum Row {
    Started(u16),
    RunFailed(u16),
    Checkpoint { attempt: u16, in_flight: bool, proven: bool },
}

/// The attempts a history authorises, read off the rows alone.
pub open spec fn legal(rows: Seq<Row>) -> bool
    decreases rows.len(),
{
    rows.len() == 0 || {
        let before = rows.drop_last();
        legal(before) && match rows.last() {
            Row::Started(attempt) => if open(before) {
                attempt == current(before)
            } else {
                granted(before) && attempt == current(before) + 1
            },
            Row::RunFailed(attempt) => open(before) && attempt == current(before),
            Row::Checkpoint { attempt, in_flight, proven } =>
                before.len() > 0 && before.last() is RunFailed
                    && attempt == current(before) + 1 && !in_flight && proven,
        }
    }
}

/// One more than the retried attempts that started.
pub open spec fn current(rows: Seq<Row>) -> int
    decreases rows.len(),
{
    if rows.len() == 0 {
        1
    } else if rows.last() is Started && granted(rows.drop_last()) {
        current(rows.drop_last()) + 1
    } else {
        current(rows.drop_last())
    }
}

pub open spec fn open(rows: Seq<Row>) -> bool {
    rows.len() == 0 || rows.last() is Started
}

pub open spec fn granted(rows: Seq<Row>) -> bool {
    rows.len() > 0 && rows.last() is Checkpoint
}

spec fn describes(state: Attempt, rows: Seq<Row>) -> bool {
    state.current == current(rows) && match state.phase {
        Phase::Open => open(rows),
        Phase::Failed => rows.len() > 0 && rows.last() is RunFailed,
        Phase::Granted => granted(rows),
    }
}

fn step(state: Attempt, row: Row) -> (out: Option<Attempt>)
    ensures
        out == match row {
            Row::Started(attempt) => match state.phase {
                Phase::Open => if attempt == state.current { Some(state) } else { None },
                Phase::Failed => None,
                Phase::Granted => if attempt == state.current + 1 {
                    Some(Attempt { current: attempt, phase: Phase::Open })
                } else { None },
            },
            Row::RunFailed(attempt) => if state.phase == Phase::Open && attempt == state.current {
                Some(Attempt { current: state.current, phase: Phase::Failed })
            } else { None },
            Row::Checkpoint { attempt, in_flight, proven } =>
                if state.phase == Phase::Failed && attempt == state.current + 1 && !in_flight && proven {
                    Some(Attempt { current: state.current, phase: Phase::Granted })
                } else { None },
        },
{
    match row {
        Row::Started(attempt) => run_attempt_kernel::start(state, attempt),
        Row::RunFailed(attempt) => run_attempt_kernel::fail(state, attempt),
        Row::Checkpoint { attempt, in_flight, proven } =>
            run_attempt_kernel::grant(state, attempt, in_flight, proven),
    }
}

proof fn legal_prefix(rows: Seq<Row>, i: int)
    requires 0 <= i <= rows.len(), legal(rows),
    ensures legal(rows.take(i)),
    decreases rows.len() - i,
{
    if i < rows.len() {
        legal_prefix(rows, i + 1);
        assert(rows.take(i + 1).drop_last() =~= rows.take(i));
    } else {
        assert(rows.take(i) =~= rows);
    }
}

/// The production functions accept a history exactly when every attempt in it
/// was authorised, and then name the attempt it is in.
fn replay(rows: &[Row]) -> (out: Option<Attempt>)
    ensures
        out.is_some() <==> legal(rows@),
        out matches Some(state) ==> describes(state, rows@),
{
    let mut state = Attempt { current: 1, phase: Phase::Open };
    let mut i: usize = 0;
    proof { assert(rows@.take(0) =~= Seq::empty()); }
    while i < rows.len()
        invariant
            i <= rows@.len(),
            legal(rows@.take(i as int)),
            describes(state, rows@.take(i as int)),
        decreases rows@.len() - i,
    {
        proof {
            let next = rows@.take(i as int + 1);
            assert(next.drop_last() =~= rows@.take(i as int));
            assert(next.last() == rows@[i as int]);
        }
        match step(state, rows[i]) {
            Some(next) => { state = next; },
            None => {
                proof {
                    if legal(rows@) { legal_prefix(rows@, i as int + 1); }
                }
                return None;
            },
        }
        i += 1;
    }
    proof { assert(rows@.take(i as int) =~= rows@); }
    Some(state)
}

/// Rewinding reopens the retried step alone, and refuses any other failure.
fn rewind(failed: &[bool], retried: usize) -> (out: Option<usize>)
    requires retried < failed@.len(),
    ensures
        out.is_some() <==> failed@[retried as int],
        out matches Some(step) ==> step == retried,
{
    let mut reopened: Option<usize> = None;
    let mut i: usize = 0;
    while i < failed.len()
        invariant
            i <= failed@.len(),
            retried < failed@.len(),
            i <= retried ==> reopened.is_none(),
            i > retried ==> failed@[retried as int] && reopened == Some(retried),
        decreases failed@.len() - i,
    {
        match run_attempt_kernel::rewound(i == retried, failed[i]) {
            Rewound::Keep => {},
            Rewound::Reopen => { reopened = Some(i); },
            Rewound::Refuse => { return None; },
        }
        i += 1;
    }
    reopened
}


/// Only an expired ask is taken back, and never more than was charged.
fn charge(executed: u64, expired_ask: bool) -> (out: u64)
    ensures
        out <= executed,
        out as int == executed - (if expired_ask && executed > 0 { 1int } else { 0int }),
{
    run_attempt_kernel::rewound_charge(executed, expired_ask)
}

}
