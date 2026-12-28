#[path = "../../crates/vb_runtime/src/shard/helpers/ask_reply.rs"]
mod ask_reply;

use ask_reply::{Judged, Reply, Room};
use vstd::prelude::*;

verus! {

pub enum Event {
    /// The run asks, in a loop perhaps the same step again. The journal row of
    /// the question tells it from every other one.
    Ask,
    /// An answer: the row of the question it is for, its slot, whether it is
    /// secret, and its length.
    Answer(u64, u16, bool, u32),
}

/// A run that asks `slot` again and again, under any answers. Every question
/// takes one answer at most, an answer to an earlier question is never taken
/// for the open one, and no answer brings in more than the plan has room for.
fn converse(events: &[Event], slot: u16, room: Room) -> (out: Ghost<Seq<(u64, bool, u32)>>)
    requires events@.len() < u64::MAX,
    ensures
        forall|i: int, j: int| 0 <= i < j < out@.len() ==> (#[trigger] out@[i]).0 < (#[trigger] out@[j]).0,
        forall|i: int| 0 <= i < out@.len() ==> (#[trigger] out@[i]).2 <= room.bytes
            && (out@[i].1 ==> room.secrets),
{
    let ghost mut taken: Seq<(u64, bool, u32)> = Seq::empty();
    let mut open: Option<u64> = None;
    let mut row: u64 = 0;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len() < u64::MAX, row <= i,
            open matches Some(at) ==> at == row,
            forall|k: int| 0 <= k < taken.len() ==> (#[trigger] taken[k]).0 <= row
                && (open is Some ==> taken[k].0 < row)
                && taken[k].2 <= room.bytes && (taken[k].1 ==> room.secrets),
            forall|j: int, k: int| 0 <= j < k < taken.len() ==> (#[trigger] taken[j]).0 < (#[trigger] taken[k]).0,
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Ask => {
                if open.is_none() {
                    row += 1;
                    open = Some(row);
                }
            },
            Event::Answer(question, answered, secret, bytes) => {
                let same = match open { Some(at) => at == *question, None => false };
                if ask_reply::speaks_for(same, *answered, slot) {
                    let reply = Reply { secret: *secret, bytes: *bytes, slot: slot as usize, resume: 0 };
                    if let Judged::Fits = ask_reply::judge(reply, room) {
                        proof { taken = taken.push((*question, *secret, *bytes)); }
                        open = None;
                    }
                }
            },
        }
        i += 1;
    }
    Ghost(taken)
}

}
