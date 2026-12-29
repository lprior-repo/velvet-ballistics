#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/derived_admission.rs"]
mod derived_admission;

use vstd::prelude::*;

verus! {

/// A compatibility match never repairs a wrong attestation for a durable policy.
fn durable_requires_both(strict: bool, journaled: bool, attested: bool, same: bool) -> (ok: bool)
    ensures ok <==> (!(strict || journaled) || (attested && same)),
{
    let stage = derived_admission::evidence(strict, journaled, attested);
    derived_admission::accepts(stage, same)
}

}
