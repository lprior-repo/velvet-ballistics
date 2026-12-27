#[path = "../../crates/vb_storage/src/admission/repeat_safety.rs"]
mod repeat_safety;

use vstd::prelude::*;

verus! {

pub struct Contract {
    pub has_effect: bool,
    pub retry_allowed: bool,
    pub repeat_is_harmless: bool,
}

/// Sending an admitted action again changes the outside world no further.
pub open spec fn repeat_changes_nothing(contract: Contract) -> bool {
    contract.has_effect ==> contract.repeat_is_harmless && contract.retry_allowed
}

/// Admission as `validate_idempotency_contracts` runs it: one unsafe contract
/// refuses the artifact, and an artifact without one is not refused.
pub fn admit_artifact(contracts: &[Contract]) -> (admitted: bool)
    ensures
        admitted == forall|i: int| 0 <= i < contracts@.len() ==> repeat_changes_nothing(#[trigger] contracts@[i]),
{
    let mut i: usize = 0;
    while i < contracts.len()
        invariant
            i <= contracts@.len(),
            forall|j: int| 0 <= j < i ==> repeat_changes_nothing(#[trigger] contracts@[j]),
        decreases contracts@.len() - i,
    {
        let c = &contracts[i];
        if !repeat_safety::admits(c.has_effect, c.retry_allowed, c.repeat_is_harmless) {
            assert(!repeat_changes_nothing(contracts@[i as int]));
            return false;
        }
        i += 1;
    }
    true
}

}
