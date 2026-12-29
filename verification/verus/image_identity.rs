#[path = "../../crates/vb_runtime/src/run_checkpoint/image_identity.rs"]
mod image_identity;

use image_identity::Identity;
use vstd::prelude::*;

verus! {

/// Equivalent to the previous checked conversions followed by equality:
/// a failed conversion cannot be hidden by matching low bits.
fn checked_dimensions(frame: (usize, usize), plan: (u16, u16)) -> (out: Identity)
    ensures
        out is Matches <==> (frame.0 <= u16::MAX && frame.1 <= u16::MAX
            && frame.0 as u16 == plan.0 && frame.1 as u16 == plan.1),
        !(out is Matches) ==> out is Dimensions,
{
    image_identity::classify(3, true, true, true, frame, (usize::from(plan.0), usize::from(plan.1)))
}

}
