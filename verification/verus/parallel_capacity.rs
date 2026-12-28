#[path = "../../crates/vb_core/src/frame/parallel_capacity.rs"]
mod parallel_capacity;

use parallel_capacity::Room;
use vstd::prelude::*;

verus! {

pub enum Move { Start(u16), Join }

spec fn lanes(open: Seq<u16>) -> int
    decreases open.len(),
{
    if open.len() == 0 { 0 } else { lanes(open.drop_last()) + open.last() }
}

/// Together blocks start and join, one inside the other. The lanes in flight are
/// always those of the open blocks, never more than the limit, and a block is
/// refused only when its branches do not fit. Asking first, as `together_start`
/// does, gives the answer that starting gives.
fn serve(moves: &[Move], limit: u16) -> (out: (u16, Vec<u16>))
    ensures out.0 == lanes(out.1@), out.0 <= limit,
{
    let mut open: Vec<u16> = Vec::new();
    let mut in_flight: u16 = 0;
    let mut i: usize = 0;
    while i < moves.len()
        invariant i <= moves@.len(), in_flight == lanes(open@), in_flight <= limit,
        decreases moves@.len() - i,
    {
        match &moves[i] {
            Move::Start(branches) => match parallel_capacity::enter(in_flight, *branches, limit) {
                Room::Lanes(next) => {
                    let ghost before = open@;
                    open.push(*branches);
                    assert(open@.drop_last() =~= before);
                    in_flight = next;
                },
                _ => { assert(in_flight + *branches > limit); },
            },
            Move::Join => {
                let ghost before = open@;
                if let Some(branches) = open.pop() {
                    assert(before.drop_last() =~= open@);
                    proof { not_negative(open@); }
                    match parallel_capacity::leave(in_flight, branches) {
                        Some(next) => in_flight = next,
                        None => { assert(false); },
                    }
                }
            },
        }
        i += 1;
    }
    (in_flight, open)
}

proof fn not_negative(open: Seq<u16>)
    ensures lanes(open) >= 0,
    decreases open.len(),
{
    if open.len() > 0 { not_negative(open.drop_last()); }
}

}
