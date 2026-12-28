#[path = "../../crates/vb_runtime/src/shard/contract_validation/contract_table.rs"]
mod contract_table;

use contract_table::Promise;
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct Contract { pub id: u16, pub allowed: bool, pub harmless: bool }

/// The table as it is checked before a run is admitted.
fn check_table(table: &[Contract]) -> (out: bool)
    ensures out == (forall|i: int| 0 <= i < table@.len() ==> (#[trigger] table@[i]).id == i),
{
    let mut i: usize = 0;
    while i < table.len()
        invariant
            i <= table@.len(),
            forall|k: int| 0 <= k < i ==> (#[trigger] table@[k]).id == k,
        decreases table@.len() - i,
    {
        if !contract_table::is_in_place(i, table[i].id) {
            return false;
        }
        i += 1;
    }
    true
}

/// Any steps of a plan, each with its action and whether it is retried, on a
/// table that was checked. When all of them bind, every step has the contract
/// of its own action, no two contracts speak for one action, and no action that
/// is retried does harm the second time.
fn bind(table: &[Contract], steps: &[(u16, bool)]) -> (out: bool)
    ensures out ==> {
        &&& forall|i: int, j: int| 0 <= i < j < table@.len() ==> (#[trigger] table@[i]).id != (#[trigger] table@[j]).id
        &&& forall|s: int| 0 <= s < steps@.len() ==> {
            let (action, retried) = #[trigger] steps@[s];
            action < table@.len() && table@[action as int].id == action
                && (retried ==> table@[action as int].harmless && table@[action as int].allowed)
        }
    },
{
    if !check_table(table) {
        return false;
    }
    let mut s: usize = 0;
    while s < steps.len()
        invariant
            s <= steps@.len(),
            forall|i: int| 0 <= i < table@.len() ==> (#[trigger] table@[i]).id == i,
            forall|k: int| 0 <= k < s ==> {
                let (action, retried) = #[trigger] steps@[k];
                action < table@.len() && table@[action as int].id == action
                    && (retried ==> table@[action as int].harmless && table@[action as int].allowed)
            },
        decreases steps@.len() - s,
    {
        let (action, retried) = steps[s];
        let at = action as usize;
        if at >= table.len() {
            return false;
        }
        let contract = table[at];
        let promise = Promise { allowed: contract.allowed, harmless: contract.harmless };
        if !contract_table::is_in_place(at, contract.id) || !contract_table::may_bind(retried, promise) {
            return false;
        }
        s += 1;
    }
    true
}

}
