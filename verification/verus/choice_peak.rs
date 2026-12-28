#[path = "../../crates/vb_core/src/budget/concurrent/choice_peak.rs"]
mod choice_peak;

use vstd::prelude::*;

verus! {

// One dimension of a choice, folded from zero as in choice_group.
pub fn arbitrary_choice(values: &[u64]) -> (out: u64)
    ensures forall|j: int| 0 <= j < values.len() ==> values[j] <= out,
        values.len() == 0 ==> out == 0,
        values.len() > 0 ==> exists|j: int| 0 <= j < values.len() && values[j] == out,
{
    let mut best = 0u64;
    let mut i = 0usize;
    while i < values.len()
        invariant i <= values.len(),
            forall|j: int| 0 <= j < i ==> values[j] <= best,
            i == 0 ==> best == 0,
            i > 0 ==> exists|j: int| 0 <= j < i && values[j] == best,
        decreases values.len() - i,
    {
        let next = values[i];
        best = choice_peak::peak(best, next);
        if best == next { assert(values[i as int] == best); }
        i += 1;
    }
    best
}

pub fn shape_reordered(a: u16, b: u16, c: u16) -> (out: (u16, u16))
    ensures out.0 == out.1, a <= out.0 && b <= out.0 && c <= out.0,
{
    (choice_peak::shape(choice_peak::shape(a, b), c),
        choice_peak::shape(b, choice_peak::shape(c, a)))
}

} // verus!
