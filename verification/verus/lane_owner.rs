#[path = "../../crates/vb_runtime/src/engine/lane_owner.rs"]
mod lane_owner;
use vstd::prelude::*;
verus! {

// Candidates have already passed the waiting-owner and cursor lookups. No
// ordering assumption: a later outer region cannot displace an inner owner.
type Candidate = (u16, usize, usize, u16, u16);
spec fn active(c: Candidate, step: u16) -> bool {
    c.1 == c.2 && c.3 <= step < c.4
}
spec fn best(rows: Seq<Candidate>, n: int, step: u16, choice: Option<u16>) -> bool {
    &&& (forall|k: int| 0 <= k < n && active(#[trigger] rows[k], step) ==> choice is Some && rows[k].0 <= choice->0)
    &&& (choice is Some ==> exists|k: int| 0 <= k < n && active(#[trigger] rows[k], step) && rows[k].0 == choice->0)
}
fn select(rows: &Vec<Candidate>, step: u16, expression: bool, recoverable: bool) -> (out: Option<u16>)
    ensures if expression && recoverable { best(rows@, rows@.len() as int, step, out) } else { out is None },
{
    if !lane_owner::ordinary(expression, recoverable) { return None; }
    let mut winner = None;
    let mut i = 0usize;
    while i < rows.len()
        invariant i <= rows@.len(), best(rows@, i as int, step, winner),
        decreases rows.len() - i,
    {
        let (id, done, index, entry, next) = rows[i];
        if lane_owner::active(done, index, entry, step, next) {
            let replace = match winner { Some(old) => lane_owner::prefer(old, id), None => true };
            if replace {
                winner = Some(id);
                assert(active(rows@[i as int], step));
            }
        }
        i += 1;
    }
    winner
}

}
