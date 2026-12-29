use vstd::prelude::*;

#[path = "../../crates/vb_storage/src/recovery/retry_identity_kernel.rs"]
mod production;

use production::Identity;

verus! {

fn retry_identity_contract(
    failed: bool,
    completed: bool,
    attempt: u16,
    authorized: u16,
    offered: Identity,
    scheduled: Identity,
    same_abi: bool,
) -> (accepted: bool)
    ensures
        accepted ==> failed && !completed && same_abi,
        accepted ==> attempt == authorized && offered.run == scheduled.run && offered.incarnation == scheduled.incarnation,
        accepted ==> offered.capacity == scheduled.capacity && offered.sequence == scheduled.sequence && offered.key == scheduled.key,
        accepted ==> offered.input == scheduled.input && offered.output == scheduled.output,
        accepted ==> offered.fence > scheduled.fence,
        failed && !completed && same_abi && attempt == authorized
            && offered.fence > scheduled.fence
            && offered == (Identity { fence: offered.fence, ..scheduled }) ==> accepted,
{
    production::accepts(failed, completed, attempt, authorized, offered, scheduled, same_abi)
}

}
