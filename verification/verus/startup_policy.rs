#[path = "../../crates/velvet_ballistics/src/ipc_serve/startup_policy.rs"]
mod startup_policy;

use startup_policy::{RunOutcome, StartupStep};
use vstd::prelude::*;

verus! {

spec fn isolated(run: (RunOutcome, bool)) -> bool {
    match run.0 {
        RunOutcome::Resumed | RunOutcome::AlreadyTerminal => true,
        RunOutcome::Expired | RunOutcome::Refused => run.1,
        RunOutcome::Broken => false,
    }
}

/// Startup serves exactly when every stored run was resumed, already over, or
/// refused without changing anything. The count is the runs it had to skip.
fn start(runs: &[(RunOutcome, bool)]) -> (out: (bool, usize))
    ensures
        out.0 == (forall|i: int| 0 <= i < runs@.len() ==> isolated(#[trigger] runs@[i])),
        out.1 <= runs@.len(),
{
    let mut i: usize = 0;
    let mut skipped: usize = 0;
    while i < runs.len()
        invariant
            skipped <= i <= runs@.len(),
            forall|j: int| 0 <= j < i ==> isolated(#[trigger] runs@[j]),
        decreases runs@.len() - i,
    {
        let run = &runs[i];
        match startup_policy::next(run.0, run.1) {
            StartupStep::Next => {},
            StartupStep::FailRun | StartupStep::SetAside => { skipped += 1; },
            StartupStep::Stop => {
                assert(!isolated(runs@[i as int]));
                return (false, skipped);
            },
        }
        i += 1;
    }
    (true, skipped)
}

/// Once an overdue run is failed durably, the next start leaves it alone.
fn expiry_happens_once()
{
    let first = startup_policy::next(RunOutcome::Expired, true);
    let second = startup_policy::next(RunOutcome::AlreadyTerminal, false);
    assert(first == StartupStep::FailRun && second == StartupStep::Next);
}

}
