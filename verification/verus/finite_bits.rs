#[path = "../../crates/vb_core/src/value/finite_bits.rs"]
mod finite_bits;
use vstd::prelude::*;
verus! {
spec fn finite(word: u64) -> bool {
    (word & 0x7ff0_0000_0000_0000u64) != 0x7ff0_0000_0000_0000u64
}
proof fn magnitude(word: u64)
    ensures finite(word) == ((word & 0x7fff_ffff_ffff_ffffu64) < 0x7ff0_0000_0000_0000u64),
{
    assert(((word & 0x7ff0_0000_0000_0000u64) != 0x7ff0_0000_0000_0000u64)
        == ((word & 0x7fff_ffff_ffff_ffffu64) < 0x7ff0_0000_0000_0000u64)) by(bit_vector);
}
fn prefix(words: &Vec<u64>) -> (n: usize)
    ensures n <= words@.len(),
        forall|k: int| 0 <= k < n ==> (#[trigger] words@[k] & 0x7fff_ffff_ffff_ffffu64) < 0x7ff0_0000_0000_0000u64,
        n < words@.len() ==> !finite(words@[n as int]),
{
    let mut n = 0usize;
    while n < words.len()
        invariant n <= words@.len(),
            forall|k: int| 0 <= k < n ==> (#[trigger] words@[k] & 0x7fff_ffff_ffff_ffffu64) < 0x7ff0_0000_0000_0000u64,
        decreases words.len() - n,
    {
        let word = words[n];
        if !finite_bits::accepted(word) { return n; }
        proof { magnitude(word); }
        n += 1;
    }
    n
}
}
