#[path = "../../crates/vb_runtime/src/recovery/full/pending/validate/recovery_pending_layout.rs"]
mod recovery_pending_layout;
use recovery_pending_layout::Abi;
use vstd::prelude::*;

verus! {
/// For the two validation stages together, no ABI can legitimize a wrong layout.
fn restore(layout: Option<(u16, u16, u16)>, action: u16, input: u16, output: u16,
           found_zero: bool, expected: Option<(bool, bool)>) -> (out: Option<Abi>)
    ensures
        (out is None) == (layout != Some((action, input, output))),
        (out == Some(Abi::Missing)) == (layout == Some((action, input, output))
            && (found_zero || expected is None)),
        (out == Some(Abi::Match)) == (layout == Some((action, input, output))
            && !found_zero && expected == Some((true, true))),
        (out == Some(Abi::Mismatch)) == (layout == Some((action, input, output))
            && !found_zero && expected is Some && expected != Some((true, true))),
{
    if recovery_pending_layout::slots(layout, action, input, output) {
        Some(recovery_pending_layout::abi(found_zero, expected))
    } else {
        None
    }
}
}
