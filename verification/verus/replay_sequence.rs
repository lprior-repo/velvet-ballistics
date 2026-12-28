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

/// A row as it lies in the store.
pub struct Stored {
    pub key: u64,
    pub envelope: u64,
    pub row: Row,
}

/// Reads the journal of a run from the store, as `events_for_run_from` does.
/// What it returns has no gap, no repeat, no row of another run and none at the
/// largest number, and every row says its number three times.
pub fn read_journal(stored: &[Stored], start: u64) -> (accepted: bool)
    ensures accepted == forall|i: int| 0 <= i < stored@.len() ==> {
        &&& (#[trigger] stored@[i]).row.same_run
        &&& stored@[i].row.seq == start + i
        &&& stored@[i].key == start + i
        &&& stored@[i].envelope == start + i
        &&& start + i < u64::MAX
    },
{
    let mut expected = start;
    let mut i: usize = 0;
    while i < stored.len()
        invariant
            i <= stored@.len(),
            expected == start + i,
            forall|j: int| 0 <= j < i ==> {
                &&& (#[trigger] stored@[j]).row.same_run
                &&& stored@[j].row.seq == start + j
                &&& stored@[j].key == start + j
                &&& stored@[j].envelope == start + j
                &&& start + j < u64::MAX
            },
        decreases stored@.len() - i,
    {
        let row = &stored[i];
        if !sequence::one_number(row.key, row.envelope, row.row.seq) {
            assert(stored@[i as int].key != start + i || stored@[i as int].envelope != start + i
                || stored@[i as int].row.seq != start + i);
            return false;
        }
        match sequence::judge(row.row.same_run, expected, row.row.seq) {
            sequence::RowOrder::InOrder => {},
            _ => { assert(!row.row.same_run || row.row.seq != start + i); return false; },
        }
        match sequence::successor(expected) {
            Some(next) => expected = next,
            None => { assert(stored@[i as int].key == start + i); return false; },
        }
        i += 1;
    }
    true
}

/// Reads a history that was handed over, as `validate_contiguous_sequences`
/// does: the first row says where it starts. It agrees with the reader above
/// on every history, except that it takes the start from the history.
pub fn read_history(rows: &[Row]) -> (accepted: bool)
    ensures accepted == (rows@.len() > 0 ==> contiguous(rows@, rows@[0].seq as int)
        && rows@[0].seq + rows@.len() <= u64::MAX),
{
    if rows.len() == 0 {
        return true;
    }
    let mut expected = rows[0].seq;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            0 < rows@.len(), i <= rows@.len(),
            expected == rows@[0].seq + i,
            forall|j: int| 0 <= j < i ==> (#[trigger] rows@[j]).same_run && rows@[j].seq == rows@[0].seq + j,
        decreases rows@.len() - i,
    {
        let row = &rows[i];
        let order = sequence::judge(row.same_run, expected, row.seq);
        if let sequence::RowOrder::WrongRun = order {
            assert(!rows@[i as int].same_run);
            return false;
        }
        let next = sequence::successor(row.seq);
        if next.is_none() {
            assert(rows@[i as int].seq == u64::MAX);
            return false;
        }
        if let sequence::RowOrder::Gap = order {
            assert(rows@[i as int].seq != rows@[0].seq + i);
            return false;
        }
        expected = next.unwrap();
        i += 1;
    }
    true
}

}
