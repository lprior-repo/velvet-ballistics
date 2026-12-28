#[path = "../../crates/vb_storage/src/magic_owner.rs"]
mod magic_owner;
use vstd::prelude::*;
verus! {
/// A mixed stream cannot be admitted under two distinct families. The
/// first foreign or unclassified record ends the admitted prefix.
fn family_prefix(kinds: Vec<Option<u32>>, magic: u32) -> (cut: usize)
    ensures cut <= kinds@.len(),
        forall|j: int| 0 <= j < cut ==> kinds@[j] == Some(magic),
        cut < kinds@.len() ==> kinds@[cut as int] != Some(magic),
        forall|other: u32| cut > 0 && other != magic ==> kinds@[0] != Some(other),
{
    let mut i = 0usize;
    while i < kinds.len()
        invariant i <= kinds@.len(),
            forall|j: int| 0 <= j < i ==> kinds@[j] == Some(magic),
        decreases kinds@.len() - i,
    {
        if !magic_owner::accepts(kinds[i], magic) { return i; }
        i += 1;
    }
    i
}
}
