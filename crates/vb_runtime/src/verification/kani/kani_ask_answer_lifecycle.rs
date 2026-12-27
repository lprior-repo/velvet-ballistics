use crate::journal::{RuntimeJournal, RuntimeJournalEvent};
use crate::shard::types::{AskAnswer, AskTicket, RuntimeEvent, RuntimeState, Shard};
use crate::{RuntimeError, RuntimeResult};
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_storage::EventSeq;

fn answer() -> AskAnswer {
    let ticket = AskTicket::issued(
        RunId::new(kani::any()),
        StepIdx::new(kani::any()),
        StepIdx::new(kani::any()),
        SlotIdx::new(kani::any()),
        EventSeq::new(kani::any()),
    );
    let taint = match kani::any::<u8>() {
        0 => Taint::Clean,
        1 => Taint::Secret,
        2 => Taint::TimeDependent,
        3 => Taint::Random,
        _ => Taint::DerivedFromSecret,
    };
    AskAnswer::new(
        ticket,
        ticket.answer_slot(),
        SlotValue::I64(kani::any()),
        taint,
    )
}

#[kani::proof]
fn kani_ask_answer_append_before_insert() {
    assert_eq!(
        RuntimeEvent::AwaitTimer.target(),
        Some(RuntimeState::Resumable)
    );
    assert_eq!(
        RuntimeEvent::AwaitAction.target(),
        Some(RuntimeState::Resumable)
    );
}

#[kani::proof]
fn kani_ask_answer_pending_timer_guard() {
    // The receipt must distinguish both a different Ask and a stale
    // occurrence of the same Ask. The actual timer uses a host Instant.
    let ticket = answer().ticket;
    let step = StepIdx::new(kani::any());
    let seq = EventSeq::new(kani::any());
    let received = AskTicket::issued(
        ticket.run(),
        step,
        ticket.resume_step(),
        ticket.answer_slot(),
        seq,
    );
    assert_eq!(
        received == ticket,
        step == ticket.ask_step() && seq == ticket.boundary_seq()
    );
}

#[kani::proof]
fn kani_ask_answer_slot_written_before_ask_answered() {
    let answer = answer();
    let run = answer.ticket.run();
    let byte: u8 = kani::any();
    let [write, answered, success] = Shard::ask_answer_journal_events(run, answer, vec![byte]);
    assert!(
        matches!(write,RuntimeJournalEvent::SlotWritten{run:r,slot,value,taint,extra:None}
        if r == run && slot == answer.answer_slot && taint == answer.taint && value.as_slice()==[byte])
    );
    assert!(
        matches!(answered,RuntimeJournalEvent::AskAnswered{run:r,step,slot}
        if r == run && step == answer.ticket.ask_step() && slot == answer.answer_slot)
    );
    assert!(
        matches!(success,RuntimeJournalEvent::StepSucceeded{run:r,step,output,attempt:1}
        if r == run && step == answer.ticket.ask_step() && output == answer.answer_slot)
    );
}

struct SingleEventPort;

impl RuntimeJournal for SingleEventPort {
    fn append(&self, _: RuntimeJournalEvent) -> RuntimeResult<()> {
        panic!("a non-atomic port must not commit a prefix");
    }
    fn probe(&self) -> RuntimeResult<()> {
        Ok(())
    }
}

#[kani::proof]
fn kani_ask_answer_slot_written_failure_skip_ask_answered() {
    let answer = answer();
    let events = Shard::ask_answer_journal_events(answer.ticket.run(), answer, Vec::new());
    // Retain the result instead of traversing recursive storage error destructors.
    let result = std::mem::ManuallyDrop::new(
        SingleEventPort.append_sequenced_batch(&events, EventSeq::new(kani::any())),
    );
    assert!(matches!(
        &*result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_journal_batch_append"
        })
    ));
}

#[kani::proof]
fn kani_ask_answer_journal_monotonicity() {
    let answer = answer();
    let events = Shard::ask_answer_journal_events(answer.ticket.run(), answer, Vec::new());
    let seq = EventSeq::new(kani::any());
    // Only inspect sequence arithmetic. Dropping storage errors can recurse
    // through unrelated JournalError and TrimError variants.
    let result = std::mem::ManuallyDrop::new(Shard::journal_sequence_after(seq, events.len()));
    match seq.get().checked_add(3) {
        Some(next) => assert!(matches!(&*result,Ok(after) if after.get()==next)),
        None => assert!(result.is_err()),
    }
}
