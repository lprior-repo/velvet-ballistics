const CALLS: [&str; 1] = ["answer_ticket::decode"];

#[path = "crates/vb_ipc/src/server/ticket.rs"]
mod ticket {
pub(crate) fn answer_target_from_ticket(ticket: u64) -> Option<AnswerTarget> {
    use super::answer_ticket::{self, Target};
    match answer_ticket::decode(ticket)? {
        Target::Step(n) => Some(AnswerTarget::Step(StepIdx::new(u16::try_from(n).ok()?))),
        Target::Slot(n) => Some(AnswerTarget::Slot(SlotIdx::new(u16::try_from(n).ok()?))),
    }
}
}
