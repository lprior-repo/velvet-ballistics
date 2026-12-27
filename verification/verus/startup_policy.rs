#[path = "../../crates/velvet_ballistics/src/ipc_serve/startup_policy.rs"]
mod startup_policy;

use startup_policy::{RunOutcome, StartupStep};
use vstd::prelude::*;

verus! {

/// Startup serves exactly when the store answered for every stored run, whatever
/// became of the runs themselves. The second value counts the runs that wait.
fn start(runs: &[RunOutcome], wait_limit: usize) -> (out: (bool, usize))
    ensures
        out.0 == (forall|i: int| 0 <= i < runs@.len() ==> #[trigger] runs@[i] != RunOutcome::Broken),
        out.1 <= wait_limit,
{
    let mut i: usize = 0;
    let mut waiting: usize = 0;
    while i < runs.len()
        invariant
            i <= runs@.len(),
            waiting <= wait_limit,
            forall|j: int| 0 <= j < i ==> #[trigger] runs@[j] != RunOutcome::Broken,
        decreases runs@.len() - i,
    {
        match startup_policy::next(runs[i], waiting < wait_limit) {
            StartupStep::Wait => { waiting += 1; },
            StartupStep::Next | StartupStep::FailRun | StartupStep::SetAside => {},
            StartupStep::Stop => {
                assert(runs@[i as int] == RunOutcome::Broken);
                return (false, waiting);
            },
        }
        i += 1;
    }
    (true, waiting)
}

/// Once an overdue run is failed durably, the next start leaves it alone.
fn expiry_happens_once(can_wait: bool)
{
    let first = startup_policy::next(RunOutcome::Expired, can_wait);
    let second = startup_policy::next(RunOutcome::AlreadyTerminal, can_wait);
    assert(first == StartupStep::FailRun && second == StartupStep::Next);
}

}
