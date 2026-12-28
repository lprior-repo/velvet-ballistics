#[path = "../../crates/vb_storage/src/register_policy.rs"]
mod register_policy;
use vstd::prelude::*;
verus! {
struct Pack {
    ins: u16, outs: u16, input: u32, output: u32, timeout: u64,
    writes: bool, external: bool, key: bool, capability: bool,
    action: bool, executor: bool, version: bool, schema: bool,
    manifest: bool, tested: bool, timing: bool, enforced: bool,
    blocked: bool, receipt: bool, namespace: u64, target: u64,
}
spec fn eligible(p: Pack, ns: u64, target: u64, reconcile: bool) -> bool {
    p.namespace == ns && p.target == target && (p.receipt || (!reconcile && p.blocked))
    && p.ins == 1 && p.outs == 1 && p.input >= 11 && p.output >= 11 && 0 < p.timeout <= 60000
    && p.writes && p.external && p.key && p.capability && p.action && p.executor && p.version && p.schema
    && p.manifest && p.tested && p.timing && p.enforced
}
/// Across reissues for one target, receipt reconciliation is a strict
/// restriction of ordinary grant eligibility, never a way to widen scope.
fn grants(packs: Vec<Pack>, ns: u64, target: u64, reconcile: bool) -> (cut: usize)
    ensures cut <= packs@.len(),
        forall|j: int| 0 <= j < cut ==> eligible(#[trigger] packs@[j],ns,target,reconcile) && eligible(packs@[j],ns,target,false),
        cut < packs@.len() ==> !eligible(packs@[cut as int],ns,target,reconcile),
{
    let mut i = 0usize;
    while i < packs.len()
        invariant i <= packs@.len(),
            forall|j: int| 0 <= j < i ==> eligible(#[trigger] packs@[j],ns,target,reconcile) && eligible(packs@[j],ns,target,false),
        decreases packs@.len() - i,
    {
        let p = &packs[i];
        let sized = register_policy::shape(p.ins,p.outs,p.input,p.output,p.timeout);
        let recovery = register_policy::recovery(p.blocked,p.receipt,reconcile);
        if !register_policy::contract(p.writes,p.external,p.key,p.capability,sized)
            || !register_policy::identity(p.action,p.executor,p.version,p.schema)
            || !register_policy::evidence(p.manifest,p.tested,p.timing,p.enforced,recovery)
            || !register_policy::scoped(p.namespace,p.target,ns,target) { return i; }
        i += 1;
    }
    i
}
}
