#[path = "../../crates/vb_runtime/src/shard/ticket_kernel.rs"]
mod ticket_kernel;

use ticket_kernel::{AttemptVerdict, Invocation};
use vstd::prelude::*;

verus! {

pub enum Row {
    /// A ticket is scheduled: its attempt and its capacity.
    Schedule(u16, u16),
    /// A result arrives: run attempt, attempt, capacity.
    Result(u16, u16, u16),
}

/// One action of one run attempt over any list of schedules and results. A
/// result is taken only for the newest attempt that was scheduled, and the
/// newest attempt never goes back, so a late worker changes nothing.
fn serve(rows: &[Row], run_attempt: u16) -> (newest: u16)
    ensures forall|i: int| 0 <= i < rows@.len() ==>
        (#[trigger] rows@[i] matches Row::Schedule(attempt, capacity) ==> attempt <= capacity ==> newest >= attempt),
{
    let mut newest: u16 = 0;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> (#[trigger] rows@[k] matches Row::Schedule(attempt, capacity)
                ==> attempt <= capacity ==> newest >= attempt),
        decreases rows@.len() - i,
    {
        match &rows[i] {
            Row::Schedule(attempt, capacity) => {
                let (attempt, fits) = ticket_kernel::scheduled_attempt(newest, *attempt, *capacity);
                if fits {
                    let ghost before = newest;
                    newest = ticket_kernel::recorded_attempt(newest, attempt);
                    assert(newest == attempt && newest >= before);
                }
            },
            Row::Result(of_run, attempt, capacity) => {
                let verdict = ticket_kernel::judge_attempt(*of_run, run_attempt, *attempt, *capacity, newest);
                assert(verdict == AttemptVerdict::Current ==>
                    *of_run == run_attempt && *attempt == newest && *attempt > 0 && *attempt <= *capacity);
            },
        }
        i += 1;
    }
    newest
}

/// A ticket is called stale only when it lies behind the pending one, never
/// for being equal to it or ahead of it, and never for another step's work.
fn stale_is_behind(ticket: Invocation, pending: Invocation) -> (out: (bool, bool))
    ensures
        out.0 || out.1 ==> ticket != pending && ticket.run == pending.run && ticket.step == pending.step
            && ticket.action == pending.action,
        out.0 ==> ticket.run_attempt < pending.run_attempt,
        out.1 ==> ticket.attempt < pending.attempt,
        !(out.0 && out.1),
{
    (
        ticket_kernel::from_earlier_run_attempt(ticket, pending),
        ticket_kernel::from_earlier_action_attempt(ticket, pending),
    )
}

}
