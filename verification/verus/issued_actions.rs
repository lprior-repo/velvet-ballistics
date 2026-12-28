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
        call.run_attempt >= before.last.run_attempt && call.attempt >= before.last.attempt
            ==> out.0.tickets == out.1.tickets && out.0.cost == out.1.cost,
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
