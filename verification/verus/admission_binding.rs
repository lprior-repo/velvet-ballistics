#[path = "../../crates/vb_storage/src/inputs/admission_binding.rs"]
mod admission_binding;

use vstd::prelude::*;

verus! {

struct Candidate {
    run: u64,
    artifact: bool,
    input: bool,
}

/// For a fixed pinned admission, even switching record formats cannot
/// produce two accepted candidates belonging to different runs.
fn scan(admitted: u64, records: Vec<Candidate>) -> (last: Option<u64>)
    ensures
        last is Some ==> last->Some_0 == admitted,
        (last is None) == (forall|j: int| 0 <= j < records@.len() ==> {
            let r = #[trigger] records@[j];
            r.run != admitted || !r.artifact || !r.input
        }),
{
    let mut i = 0usize;
    let mut last = None;
    while i < records.len()
        invariant
            i <= records@.len(),
            last is Some ==> last->Some_0 == admitted,
            (last is None) == (forall|j: int| 0 <= j < i ==> {
                let r = #[trigger] records@[j];
                r.run != admitted || !r.artifact || !r.input
            }),
        decreases records@.len() - i,
    {
        let r = &records[i];
        if admission_binding::matches_record(r.run, admitted, r.artifact, r.input) {
            last = Some(r.run);
        }
        i += 1;
    }
    last
}

}
