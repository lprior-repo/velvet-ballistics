#[path = "../../crates/vb_core/src/manual_gate/receipt_shape.rs"]
mod receipt_shape;

use vstd::prelude::*;

verus! {

pub fn issue_and_bind(approval: bool, actor: bool, digest: bool, escalated: bool, trust: bool) -> (ok: bool)
    ensures ok == (approval && actor && digest && !escalated && trust),
{
    let issued = receipt_shape::issuable(true, actor, digest, approval);
    issued && receipt_shape::field(approval, issued, digest)
        && receipt_shape::bound(escalated, approval, trust, issued)
}

pub fn replay_shape(approval: bool, plain: bool, signed: bool, trust: bool, escalation: bool) -> (ok: bool)
    ensures ok ==> plain == signed && signed == approval,
        ok && escalation ==> !signed && !trust,
{
    receipt_shape::field(approval, plain, true)
        && receipt_shape::bound(escalation, approval, trust, signed)
}

} // verus!
