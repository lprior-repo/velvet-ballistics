#[path = "../../crates/vb_storage/src/inputs/submission/storage_submission_identity.rs"]
mod storage_submission_identity;

use vstd::prelude::*;

verus! {

struct Issue {
    digest: u64,
    recorded: u64,
    evidence: u64,
    input: u64,
}

/// Opaque equality labels, not truncated digests. Across reissuances the
/// artifact may change, but every accepted input and evidence must agree
/// with each other at that issuance and with the fixed submission context.
fn reissue(issues: Vec<Issue>, run: bool, compiled: bool, source: bool, workflow: bool) -> (ok: bool)
    ensures
        ok ==> forall|k: int| 0 <= k < issues@.len() ==> {
            let r = #[trigger] issues@[k];
            r.input == r.evidence && r.recorded == r.digest && r.input == r.digest
                && run && compiled && source && workflow
        },
{
    let mut i = 0usize;
    while i < issues.len()
        invariant
            i <= issues@.len(),
            forall|k: int| 0 <= k < i ==> {
                let r = #[trigger] issues@[k];
                r.input == r.evidence && r.recorded == r.digest && r.input == r.digest
                    && run && compiled && source && workflow
            },
        decreases issues@.len() - i,
    {
        let r = &issues[i];
        if !storage_submission_identity::coherent(r.digest == r.recorded, r.digest == r.evidence,
            r.digest == r.input, run, compiled, source, workflow) {
            return false;
        }
        i += 1;
    }
    true
}

}
