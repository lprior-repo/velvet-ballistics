#[path = "../../crates/vb_storage/src/admission/verification/evidence_check.rs"]
mod evidence_check;

use vstd::prelude::*;

verus! {

pub fn reconstruct_then_compare(source: bool, policy: bool, ir: bool, proof: bool,
    capabilities: bool, canonical: bool, named: bool) -> (ok: bool)
    ensures ok == (canonical && named && source && policy && ir && proof && capabilities),
{
    evidence_check::checksum(canonical, named)
        && evidence_check::bindings(source, policy, ir, proof, capabilities)
}

pub fn recheck_strict(named: bool, proof: bool) -> (ok: bool)
    ensures ok == (named && proof),
{
    evidence_check::supported(false, false, true)
        && reconstruct_then_compare(true, true, true, proof, true, true, named)
}

} // verus!
