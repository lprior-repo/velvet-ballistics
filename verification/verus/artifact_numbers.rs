#[path = "../../crates/vb_storage/src/journal/artifact_acceptance/numbering.rs"]
mod numbering;

use vstd::prelude::*;

verus! {

/// Artifacts are accepted one after another. The counter and the artifact are
/// written in one batch: `commits` says which batches the store took. Every
/// accepted artifact has a larger number than the ones before it, none has
/// zero, and a batch that failed leaves no trace.
fn accept(commits: &[bool]) -> (accepted: Vec<u64>)
    ensures
        forall|i: int| 0 <= i < accepted@.len() ==> 0 < #[trigger] accepted@[i],
        forall|i: int, j: int| 0 <= i < j < accepted@.len() ==> accepted@[i] < accepted@[j],
{
    let mut accepted: Vec<u64> = Vec::new();
    let mut counter: Option<u64> = None;
    let mut i: usize = 0;
    while i < commits.len()
        invariant
            i <= commits@.len(),
            counter == (if accepted@.len() == 0 { None } else { Some(accepted@.last()) }),
            forall|k: int| 0 <= k < accepted@.len() ==> 0 < #[trigger] accepted@[k],
            forall|k: int, l: int| 0 <= k < l < accepted@.len() ==> accepted@[k] < accepted@[l],
        decreases commits@.len() - i,
    {
        let Some(next) = numbering::next_number(numbering::last_issued(counter)) else {
            return accepted;
        };
        if commits[i] {
            counter = Some(next);
            accepted.push(next);
        }
        i += 1;
    }
    accepted
}

}
