#[path = "../../crates/vb_runtime/src/manual_gate/receipt_check.rs"]
mod receipt_check;

use vstd::prelude::*;

verus! {

pub fn rebind(authorized: bool, risk: bool, binding: bool, evidence: bool, prompt: bool,
    plain_digest: bool, bound_digest: bool) -> (ok: bool)
    ensures ok == (authorized && risk && binding && evidence && prompt && plain_digest && bound_digest),
{
    let policy = receipt_check::bound(true, true, true, authorized, risk, true, binding);
    let base = receipt_check::plain(true, true, true, true, evidence, prompt);
    policy && base && plain_digest && bound_digest
}

pub fn wrong_run(gate: bool, action: bool, actor: bool) -> (ok: bool)
    ensures !ok,
{
    receipt_check::bound(true, action, true, true, true, true, true)
        && receipt_check::plain(true, actor, gate, false, true, true)
}

} // verus!
