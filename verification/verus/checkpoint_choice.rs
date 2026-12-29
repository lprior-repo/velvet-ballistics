#[path = "../../crates/vb_runtime/src/runtime/checkpoint_startup/choice.rs"]
mod choice;

use vstd::prelude::*;

verus! {
fn authoritative(enabled: bool, shadow: bool, selected: bool, full: u64, candidate: u64) -> (product: u64)
    ensures
        !enabled || shadow || !selected ==> product == full,
        enabled && !shadow && selected ==> product == candidate,
{
    if choice::use_image(enabled, shadow, selected) { candidate } else { full }
}
fn retry(on: bool, selected: bool, refused: bool, clean: bool) -> (again: bool)
    ensures
        !on || !selected || !refused || !clean ==> !again,
        on && selected && refused && clean ==> again,
{
    choice::retry_full(on, selected, refused, clean)
}
} // verus!
