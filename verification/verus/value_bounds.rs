#[path = "../../crates/vb_core/src/value_store/value_bounds.rs"]
mod value_bounds;
use vstd::prelude::*;
verus! {

type Row = (usize, usize, usize, bool, bool);
spec fn valid(row: Row, limit: usize) -> bool {
    row.0 == row.1 && row.1 <= limit && row.2 < row.0 && (!row.3 ==> row.4)
}
fn scan(rows: &Vec<Row>, limit: usize, cap: usize) -> (ok: bool)
    ensures ok == (0 < limit <= cap && forall|k: int| 0 <= k < rows@.len() ==> valid(#[trigger] rows@[k], limit)),
{
    if !value_bounds::budget(limit, cap) { return false; }
    let mut i = 0usize;
    while i < rows.len()
        invariant 0 < limit <= cap, i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> valid(#[trigger] rows@[k], limit),
        decreases rows.len() - i,
    {
        let (values, markers, index, present, clean) = rows[i];
        if !value_bounds::paired(values, markers) || !value_bounds::within(values, limit)
            || !value_bounds::exists(index, values) || !value_bounds::valid_cell(present, clean) { return false; }
        i += 1;
    }
    true
}

}
