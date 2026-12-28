#[path = "../../crates/vb_runtime/src/runtime/recovery_product/immediate_retry/decision_kernel.rs"]
mod decision_kernel;

use decision_kernel::{Decision, Row};
use vstd::prelude::*;

verus! {

/// Row `k` is the first one from `from` on that moves the run.
spec fn first_move(rows: Seq<Row>, from: int, k: int) -> bool {
    &&& from <= k < rows.len()
    &&& !(rows[k] is Bystander)
    &&& forall|j: int| from <= j < k ==> (#[trigger] rows[j]) is Bystander
}

/// Reading the rows behind a failure one by one finds the decision exactly where a reader
/// that looks ahead finds it: in the first row that moves the run, or, when the failed step
/// starts again, in the first one behind that. Rows of a server start in between change
/// nothing, and a journal that ends before the decision is not taken for one that made it.
fn decided(rows: &[Row]) -> (out: bool)
    ensures out <==> exists|k: int| #[trigger] first_move(rows@, 0, k) && (
        rows@[k] is RunFailed || rows@[k] is HandlerStarted
        || (rows@[k] is StepRestarted
            && exists|m: int| #[trigger] first_move(rows@, k + 1, m) && rows@[m] is NextAttempt)),
{
    let mut at = Decision::Open;
    let mut i: usize = 0;
    let ghost mut start: int = 0;
    while i < rows.len()
        invariant_except_break
            at is Open || at is Restarted,
        invariant
            i <= rows@.len(),
            at is Open ==> forall|j: int| 0 <= j < i ==> (#[trigger] rows@[j]) is Bystander,
            at is Restarted ==> first_move(rows@, 0, start) && rows@[start] is StepRestarted
                && start < i && forall|j: int| start < j < i ==> (#[trigger] rows@[j]) is Bystander,
        ensures
            at is Taken ==> exists|k: int| #[trigger] first_move(rows@, 0, k) && (
                rows@[k] is RunFailed || rows@[k] is HandlerStarted
                || (rows@[k] is StepRestarted
                    && exists|m: int| #[trigger] first_move(rows@, k + 1, m) && rows@[m] is NextAttempt)),
            !(at is Taken) ==> forall|k: int| #[trigger] first_move(rows@, 0, k) ==>
                !(rows@[k] is RunFailed) && !(rows@[k] is HandlerStarted)
                && (rows@[k] is StepRestarted ==>
                    forall|m: int| #[trigger] first_move(rows@, k + 1, m) ==> !(rows@[m] is NextAttempt)),
        decreases rows@.len() - i,
    {
        let ghost before = at;
        at = decision_kernel::after(at, rows[i]);
        proof {
            if before is Open && !(rows@[i as int] is Bystander) {
                assert(first_move(rows@, 0, i as int));
                assert forall|k: int| #[trigger] first_move(rows@, 0, k) implies k == i by {
                    if k < i { assert(rows@[k] is Bystander); }
                    if k > i { assert(rows@[i as int] is Bystander); }
                }
                if at is Restarted { start = i as int; }
            }
            if before is Restarted && !(rows@[i as int] is Bystander) {
                assert(first_move(rows@, start + 1, i as int));
                assert forall|k: int| #[trigger] first_move(rows@, 0, k) implies k == start by {
                    if k < start { assert(rows@[k] is Bystander); }
                    if k > start { assert(rows@[start] is Bystander); }
                }
                assert forall|m: int| #[trigger] first_move(rows@, start + 1, m) implies m == i by {
                    if m < i { assert(rows@[m] is Bystander); }
                    if m > i { assert(rows@[i as int] is Bystander); }
                }
            }
        }
        i += 1;
        if matches!(at, Decision::Taken | Decision::Missing) {
            break;
        }
        proof {
            if i == rows@.len() {
                if at is Open {
                    assert forall|k: int| #[trigger] first_move(rows@, 0, k) implies false by {
                        assert(rows@[k] is Bystander);
                    }
                } else {
                    assert forall|k: int| #[trigger] first_move(rows@, 0, k) implies k == start by {
                        if k < start { assert(rows@[k] is Bystander); }
                        if k > start { assert(rows@[start] is Bystander); }
                    }
                    assert forall|m: int| #[trigger] first_move(rows@, start + 1, m) implies false by {
                        assert(rows@[m] is Bystander);
                    }
                }
            }
        }
    }
    decision_kernel::is_taken(at)
}

}
