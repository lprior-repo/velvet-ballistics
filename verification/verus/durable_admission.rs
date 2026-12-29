#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/durable_admission.rs"]
mod durable_admission;

use durable_admission::Agreement;
use vstd::prelude::*;

verus! {

/// The other rows cannot compensate for a different tenant or policy pin.
fn authority_required(a: Agreement) -> (ok: bool)
    ensures !a.tenant || !a.policy || !a.pin ==> !ok,
{
    durable_admission::agrees(a)
}

}
