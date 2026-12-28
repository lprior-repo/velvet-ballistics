#[path = "../../crates/vb_core/src/engine/operand_policy.rs"]
mod operand_policy;
use vstd::prelude::*;
verus! {

fn choose(branches: &Vec<(bool, u16)>, fallback: Option<u16>) -> (out: Option<u16>)
    ensures
        (forall|k: int| 0 <= k < branches@.len() ==> !(#[trigger] branches@[k]).0) ==> out == fallback,
        forall|k: int| 0 <= k < branches@.len() && (#[trigger] branches@[k]).0 &&
            (forall|j: int| 0 <= j < k ==> !(#[trigger] branches@[j]).0) ==> out == Some(branches@[k].1),
{
    let mut i = 0usize;
    while operand_policy::remaining(i, branches.len())
        invariant i <= branches@.len(), forall|k: int| 0 <= k < i ==> !(#[trigger] branches@[k]).0,
        decreases branches.len() - i,
    {
        let (take, target) = branches[i];
        if let Some(chosen) = operand_policy::selected(take, target) {
            assert forall|k: int| 0 <= k < branches@.len() && (#[trigger] branches@[k]).0 &&
                (forall|j: int| 0 <= j < k ==> !(#[trigger] branches@[j]).0) implies k == i by {
                if k > i { assert(!branches@[i as int].0); }
            }
            return Some(chosen);
        }
        i += 1;
    }
    fallback
}
fn suspend(boolean: bool, times: &Vec<(bool,bool)>) -> (ok: bool)
    ensures ok == (!boolean && forall|k: int| 0 <= k < times@.len() ==> (#[trigger] times@[k]).0 || times@[k].1),
{
    if !operand_policy::prompt(boolean) { return false; }
    let mut i = 0usize;
    while i < times.len()
        invariant i <= times@.len(), forall|k: int| 0 <= k < i ==> (#[trigger] times@[k]).0 || times@[k].1,
        decreases times.len() - i,
    {
        if !operand_policy::numeric(times[i].0, times[i].1) { return false; }
        i += 1;
    }
    true
}

}
