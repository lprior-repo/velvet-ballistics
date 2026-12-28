#[path = "../../crates/vb_core/src/action/ticket_match.rs"]
mod ticket_match;
use vstd::prelude::*;
verus! {

use ticket_match::Invocation;
fn refence(rows: &Vec<Invocation>, issued: Invocation, step_key: u128, legacy: u128) -> (n: usize)
    ensures n <= rows@.len(),
        forall|k: int| 0 <= k < n ==> #[trigger] rows@[k] == issued && 0 < issued.5 <= issued.7
            && (issued.6 == step_key || issued.6 == legacy),
        n < rows@.len() ==> rows@[n as int] != issued || issued.5 == 0 || issued.5 > issued.7
            || (issued.6 != step_key && issued.6 != legacy),
{
    let mut n = 0usize;
    let mut last = issued;
    while n < rows.len()
        invariant n <= rows@.len(), last == issued,
            forall|k: int| 0 <= k < n ==> #[trigger] rows@[k] == issued && 0 < issued.5 <= issued.7
                && (issued.6 == step_key || issued.6 == legacy),
        decreases rows.len() - n,
    {
        let row = rows[n];
        if !ticket_match::same(row, last) || !ticket_match::at(row.1, issued.1)
            || !ticket_match::permitted(row.5, row.7) || !ticket_match::valid_key(row.6, step_key, legacy) { return n; }
        last = row;
        n += 1;
    }
    n
}

}
