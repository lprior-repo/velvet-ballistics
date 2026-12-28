#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// An answer, as far as the run has to have room for it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) secret: bool,
    pub(crate) bytes: u32,
    pub(crate) slot: usize,
    pub(crate) resume: usize,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Room {
    pub(crate) secrets: bool,
    pub(crate) bytes: u32,
    pub(crate) slots: usize,
    pub(crate) steps: usize,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Judged {
    Fits,
    Secret,
    TooLong,
    OutOfPlace,
}

/// Whether the plan of the run has room for the answer.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Fits <==> (reply.secret ==> room.secrets) && reply.bytes <= room.bytes
        && reply.slot < room.slots && reply.resume < room.steps,
    out is Secret <==> reply.secret && !room.secrets,
    out is TooLong ==> reply.bytes > room.bytes,
))]
pub(crate) const fn judge(reply: Reply, room: Room) -> Judged {
    if reply.secret && !room.secrets {
        Judged::Secret
    } else if reply.bytes > room.bytes {
        Judged::TooLong
    } else if reply.slot >= room.slots || reply.resume >= room.steps {
        Judged::OutOfPlace
    } else {
        Judged::Fits
    }
}

/// Whether an answer is one to the question that is open now: it carries the
/// very ticket of that question and fills the slot that the ticket names.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (same_question && slot == asked_slot),
))]
pub(crate) const fn speaks_for(same_question: bool, slot: u16, asked_slot: u16) -> bool {
    same_question && slot == asked_slot
}
