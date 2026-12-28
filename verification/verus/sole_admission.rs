#[path = "../../crates/vb_runtime/src/recovery/readers/admission_kernel.rs"]
mod admission_kernel;

use admission_kernel::Admissions;
use vstd::prelude::*;

verus! {

spec fn admissions(rows: Seq<bool>) -> int
    decreases rows.len(),
{
    if rows.len() == 0 { 0 } else {
        admissions(rows.drop_last()) + (if rows.last() { 1int } else { 0 })
    }
}

/// A history is trusted exactly when one of its rows is an admission, wherever the others
/// would stand: a second one behind the steps is seen too.
fn trusted(is_admission: &[bool]) -> (out: bool)
    ensures out <==> admissions(is_admission@) == 1,
{
    let mut rows = Admissions::None;
    let mut i: usize = 0;
    while i < is_admission.len()
        invariant
            i <= is_admission@.len(),
            admissions(is_admission@.subrange(0, i as int)) >= 0,
            rows is None <==> admissions(is_admission@.subrange(0, i as int)) == 0,
            rows is One <==> admissions(is_admission@.subrange(0, i as int)) == 1,
        decreases is_admission@.len() - i,
    {
        proof {
            let now = is_admission@.subrange(0, i + 1);
            assert(now.drop_last() =~= is_admission@.subrange(0, i as int));
        }
        if is_admission[i] {
            rows = admission_kernel::one_more(rows);
        }
        i += 1;
    }
    proof { assert(is_admission@.subrange(0, i as int) =~= is_admission@); }
    admission_kernel::is_sole(rows)
}

}
