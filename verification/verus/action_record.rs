#[path = "../../crates/vb_storage/src/recovery/action_record_kernel.rs"]
mod record;

use record::{Held, Verdict};
use vstd::prelude::*;

verus! {

/// One row about one action at one step. Numbers stand for tickets.
pub enum Row {
    Scheduled(u64),
    Completed(u64, u64),
    Failed,
    RetryGranted(u64),
}

/// What the tracker holds for the action.
struct Tracker {
    schedule: Option<u64>,
    completion: Option<(u64, u64)>,
    failed: bool,
    granted: bool,
}

fn held(found: Option<u64>, offered: u64) -> (out: Held)
    ensures out == (match found { None => Held::Nothing, Some(t) => if t == offered { Held::Same } else { Held::Other } }),
{
    record::compare(match found { None => None, Some(t) => Some(t == offered) })
}

/// The bookkeeping that keeps effects from repeating: a completion is recorded
/// only against its own schedule, and once for each schedule.
spec fn sound(t: Tracker, schedules: int, completions: int) -> bool {
    &&& t.completion matches Some(done) ==> t.schedule == Some(done.0)
    &&& completions <= schedules
    &&& t.schedule is Some && t.completion is None ==> completions < schedules
    &&& t.granted ==> t.failed && t.completion is None
}

/// Replays any history of one action. However the rows repeat, contradict each
/// other or arrive out of order, no schedule is completed twice, and a retry
/// needs a new schedule, which is granted once for each failure.
fn replay(rows: &[Row]) -> (out: (Ghost<int>, Ghost<int>))
    ensures out.1@ <= out.0@,
{
    let mut t = Tracker { schedule: None, completion: None, failed: false, granted: false };
    let ghost mut schedules: int = 0;
    let ghost mut completions: int = 0;
    let mut i: usize = 0;
    while i < rows.len()
        invariant i <= rows@.len(), sound(t, schedules, completions),
        decreases rows@.len() - i,
    {
        match &rows[i] {
            Row::Scheduled(ticket) => {
                if t.granted {
                    // consume_retry: the failure and its schedule are spent.
                    t = Tracker { schedule: None, completion: None, failed: false, granted: false };
                }
                let resolved = t.failed || t.completion.is_some();
                match record::schedule(resolved, held(t.schedule, *ticket)) {
                    Verdict::Apply => {
                        t.schedule = Some(*ticket);
                        proof { schedules = schedules + 1; }
                    },
                    _ => {},
                }
            },
            Row::Completed(ticket, value) => {
                let schedule = held(t.schedule, *ticket);
                let completion = record::compare(match t.completion {
                    None => None,
                    Some(c) => Some(c.0 == *ticket && c.1 == *value),
                });
                let resolved = t.failed || t.completion.is_some();
                // require_scheduled_ticket refuses a completion without a schedule.
                if let Held::Same = schedule {
                    match record::complete(schedule, completion, resolved) {
                        Verdict::Apply => {
                            t.completion = Some((*ticket, *value));
                            proof { completions = completions + 1; }
                        },
                        _ => {},
                    }
                }
            },
            Row::Failed => {
                if t.completion.is_none() { t.failed = true; }
            },
            Row::RetryGranted(ticket) => {
                if record::may_grant_retry(t.failed, t.completion.is_some(), held(t.schedule, *ticket), t.granted) {
                    t.granted = true;
                }
            },
        }
        i += 1;
    }
    (Ghost(schedules), Ghost(completions))
}

}
