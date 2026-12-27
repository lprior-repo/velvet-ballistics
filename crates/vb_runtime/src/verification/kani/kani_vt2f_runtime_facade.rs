#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::shard::types::{AskAnswer, AskTicket};
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_storage::EventSeq;

// Check the actual answer crossing the facade. Admission and scheduling
// decisions belong to their dedicated harnesses, not a copied facade model.
#[kani::proof]
fn vt2f_runtime_facade_semantics() {
    let run = RunId::new(kani::any());
    let ask = StepIdx::new(kani::any());
    let resume = StepIdx::new(kani::any());
    let slot = SlotIdx::new(kani::any());
    let seq = EventSeq::new(kani::any());
    let ticket = AskTicket::issued(run, ask, resume, slot, seq);
    let submitted = SlotIdx::new(kani::any());
    let value = match kani::any::<u8>() {
        0 => SlotValue::Bool(kani::any()),
        1 => SlotValue::I64(kani::any()),
        _ => SlotValue::Null,
    };
    let taint = match kani::any::<u8>() {
        0 => Taint::Clean,
        1 => Taint::DerivedFromSecret,
        _ => Taint::Secret,
    };
    let answer = AskAnswer::new(ticket, submitted, value, taint);
    assert_eq!(answer.ticket.run(), run);
    assert_eq!(answer.ticket.ask_step(), ask);
    assert_eq!(answer.ticket.resume_step(), resume);
    assert_eq!(answer.ticket.boundary_seq(), seq);
    assert_eq!(answer.ticket.answer_slot(), slot);
    assert_eq!(answer.answer_slot, submitted);
    assert_eq!(answer.value, value);
    assert_eq!(answer.taint, taint);
    assert_eq!(answer.encoded_len, 0);
}
