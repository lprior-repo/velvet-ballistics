#[path = "../../crates/vb_runtime/src/shard/issued.rs"]
mod issued;

use vstd::prelude::*;

verus! {

/// Recovery reads the pending ticket from the journal and restores it once more: a ticket
/// that is already counted changes nothing.
fn a_ticket_counts_once(before: issued::Issued, call: issued::Call) -> (out: (
    issued::Issued,
    issued::Issued,
))
    requires
        before.tickets < u64::MAX,
        before.cost < u64::MAX,
    ensures
        out.0.tickets == out.1.tickets,
        out.0.cost == out.1.cost,
{
    let once = issued::after(before, call);
    let twice = issued::after(once, call);
    (once, twice)
}

/// `passes` passes of a loop that calls one action, each with its own sequence number,
/// issue `passes` tickets.
fn passes_of_a_loop_are_all_counted(step: u16, passes: u64) -> (out: issued::Issued)
    requires
        passes < u64::MAX,
    ensures
        out.tickets == passes,
        out.cost == passes,
{
    let mut state = issued::Issued {
        last: issued::Call { run_attempt: 1, step, seq: 0, attempt: 1 },
        tickets: 0,
        cost: 0,
    };
    let mut pass = 0u64;
    while pass < passes
        invariant
            pass <= passes < u64::MAX,
            state.tickets == pass,
            state.cost == pass,
            state.last.run_attempt == 1,
            state.last.step == step,
            pass > 0 ==> state.last.seq == pass - 1,
        decreases passes - pass,
    {
        state = issued::after(state, issued::Call { run_attempt: 1, step, seq: pass, attempt: 1 });
        pass += 1;
    }
    state
}

spec fn same_call(a: issued::Call, b: issued::Call) -> bool {
    a.step == b.step && a.seq == b.seq
}

/// Dispatch `i` belongs to the same run attempt as the one before it, and is a later
/// attempt if it is the same call.
spec fn follows(calls: Seq<issued::Call>, i: int) -> bool {
    &&& calls[i].run_attempt == calls[i - 1].run_attempt
    &&& same_call(calls[i - 1], calls[i]) ==> calls[i - 1].attempt < calls[i].attempt
}

/// How many of the first `n` dispatches began a call.
spec fn begun(calls: Seq<issued::Call>, n: int) -> nat
    decreases n,
{
    if n <= 0 {
        0
    } else if n > 1 && same_call(calls[n - 2], calls[n - 1]) {
        begun(calls, n - 1)
    } else {
        begun(calls, n - 1) + 1
    }
}

/// Any history of one run attempt: retries, the next pass, a handler and its retries, in
/// whatever order, also when the next pass starts at a lower attempt than the last call
/// had reached. Every dispatch costs one unit, and every call is one ticket.
fn every_dispatch_is_counted_once(calls: &[issued::Call]) -> (out: issued::Issued)
    requires
        calls@.len() < u64::MAX,
        forall|i: int| 0 < i < calls@.len() ==> #[trigger] follows(calls@, i),
    ensures
        out.cost == calls@.len(),
        out.tickets == begun(calls@, calls@.len() as int),
{
    let mut state = issued::Issued {
        last: issued::Call { run_attempt: 0, step: 0, seq: 0, attempt: 0 },
        tickets: 0,
        cost: 0,
    };
    let mut at: usize = 0;
    while at < calls.len()
        invariant
            at <= calls@.len() < u64::MAX,
            forall|i: int| 0 < i < calls@.len() ==> #[trigger] follows(calls@, i),
            state.cost == at,
            state.tickets == begun(calls@, at as int),
            state.tickets <= at,
            at > 0 ==> state.tickets > 0 && state.last == calls@[at - 1],
        decreases calls@.len() - at,
    {
        assert(at > 0 ==> follows(calls@, at as int));
        state = issued::after(state, calls[at]);
        at += 1;
    }
    state
}

/// A retry is no new ticket.
fn a_retry_costs_a_unit_and_no_ticket(before: issued::Issued) -> (out: issued::Issued)
    requires
        0 < before.tickets,
        before.cost < u64::MAX,
        before.last.attempt < u16::MAX,
    ensures
        out.tickets == before.tickets,
        out.cost == before.cost + 1,
{
    let last = before.last;
    issued::after(before, issued::Call { attempt: last.attempt + 1, ..last })
}

}
