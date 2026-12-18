#[path = "../../crates/vb_core/src/action/retry.rs"]
pub mod retry;

use vstd::prelude::*;

verus! {

pub exec fn advance(recorded: u16, ticket: u16, limit: u16) -> (out: Option<u16>)
    ensures
        out.is_some() == (0 < ticket < limit && recorded < limit),
        out.is_some() ==> ticket < out.unwrap() <= limit && recorded < out.unwrap(),
        out.is_some() ==> out.unwrap() == ticket + 1 || out.unwrap() == recorded + 1,
{
    retry::next_attempt(recorded, ticket, limit)
}

pub exec fn replay_agrees(ticket: u16, limit: u16) -> (out: (bool, bool, Option<u16>))
    ensures
        out.0 == (0 < ticket <= limit),
        out.1 == out.2.is_some(),
        out.1 == (out.0 && ticket != limit),
        out.1 ==> out.2.unwrap() == ticket + 1,
{
    (
        retry::valid_ticket(ticket, limit),
        retry::can_advance(ticket, limit),
        advance(ticket, ticket, limit),
    )
}

} // verus!
