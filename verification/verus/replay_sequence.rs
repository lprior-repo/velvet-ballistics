#[path = "../../crates/vb_storage/src/codec/sequence.rs"]
mod sequence;

use vstd::prelude::*;

verus! {

pub struct Row {
    pub same_run: bool,
    pub seq: u64,
}

pub open spec fn contiguous(rows: Seq<Row>, start: int) -> bool {
    forall|i: int| 0 <= i < rows.len() ==> (#[trigger] rows[i]).same_run && rows[i].seq == start + i
}

/// Reads rows as `validate_replay_sequence` does: judge the row, then step the
/// expected number. A history is accepted only when no row is foreign, missing,
/// repeated or out of order. It is refused only for such a row, or because the
/// numbers ran out.
pub fn replay(rows: &[Row], start: u64) -> (accepted: bool)
    ensures
        accepted ==> contiguous(rows@, start as int),
        !accepted ==> !contiguous(rows@, start as int) || start + rows@.len() > u64::MAX,
{
    let mut expected = start;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            expected == start + i,
            contiguous(rows@.take(i as int), start as int),
        decreases rows@.len() - i,
    {
        let row = &rows[i];
        assert(rows@.take(i + 1).drop_last() =~= rows@.take(i as int));
        match sequence::judge(row.same_run, expected, row.seq) {
            sequence::RowOrder::InOrder => {},
            _ => { assert(!contiguous(rows@, start as int)); return false; },
        }
        assert(contiguous(rows@.take(i + 1), start as int)) by {
            assert forall|j: int| 0 <= j < i + 1 implies (#[trigger] rows@.take(i + 1)[j]).same_run
                && rows@.take(i + 1)[j].seq == start + j by {
                if j < i { assert(rows@.take(i as int)[j] == rows@[j]); }
            }
        }
        match sequence::successor(expected) {
            Some(next) => expected = next,
            None => return false,
        }
        i += 1;
    }
    assert(rows@.take(i as int) =~= rows@);
    true
}

}
