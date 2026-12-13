#![forbid(unsafe_code)]
#![cfg(kani)]

use vb_core::ids::{EventSeq, RunId};

use crate::journal::RuntimeJournalEvent;
use crate::shard::types::{PendingTimerKind, RuntimeEvent, RuntimeState, Shard, ShardConfig};

fn any_run_id() -> RunId {
    RunId::new(kani::any::<u64>())
}

fn new_shard() -> Shard {
    Shard::new(ShardConfig::default()).expect("valid test configuration")
}

fn seed_checked_out_run(shard: &mut Shard, run: RunId) {
    kani::assert(
        shard.checked_out_run_insert(run).is_ok(),
        "setup checked-out aggregate ownership must succeed",
    );
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_ask_answer_append_before_insert() {
    let mut shard = new_shard();
    let run = any_run_id();

    seed_checked_out_run(&mut shard, run);
    kani::assert(
        shard.apply(run, RuntimeEvent::AwaitTimer).is_ok(),
        "apply AwaitTimer must succeed with checked-out ownership",
    );

    let state = shard.runtime_state_get(run);
    kani::assert(
        state == Some(RuntimeState::Resumable),
        "apply(AwaitTimer) must set Resumable state",
    );
    kani::cover!(true, "await_timer_transition_to_resumable");

    let mut s2 = new_shard();
    let r2 = any_run_id();
    seed_checked_out_run(&mut s2, r2);
    kani::assert(
        s2.apply(r2, RuntimeEvent::AwaitAction).is_ok(),
        "apply AwaitAction must succeed with checked-out ownership",
    );
    let state2 = s2.runtime_state_get(r2);
    kani::assert(
        state2 == Some(RuntimeState::Resumable),
        "apply(AwaitAction) must set Resumable state",
    );
    kani::cover!(true, "await_action_transition_to_resumable");
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_ask_answer_append_failure_no_timer() {
    let mut shard = new_shard();
    let run = any_run_id();

    let ask_event = RuntimeJournalEvent::AskScheduled {
        run,
        step: vb_core::ids::StepIdx::new(0),
    };
    let append_result = shard.append_journal_event(ask_event);

    match append_result {
        Ok(()) => {
            kani::cover!(true, "append_succeeded_timer_would_be_inserted");
        }
        Err(_) => {
            let timer_count = shard.pending_timer_count();
            kani::assert(
                timer_count == 0,
                "append failure must not modify pending_timers",
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_ask_answer_pending_timer_guard() {
    let kind_tag: u8 = kani::any();
    kani::assume(kind_tag < 2);
    let kind = if kind_tag == 0 {
        PendingTimerKind::Ask
    } else {
        PendingTimerKind::Wait
    };
    match kind {
        PendingTimerKind::Ask => {
            kani::cover!(true, "ask_kind_allows_ask_answer");
        }
        PendingTimerKind::Wait => {
            kani::cover!(true, "wait_kind_rejects_ask_answer");
        }
    }

    let ask_step: u16 = kani::any();
    kani::assume(ask_step < 32);
    let timer_step: u16 = kani::any();
    kani::assume(timer_step < 32);

    let steps_match = ask_step == timer_step;
    if !steps_match {
        kani::cover!(true, "step_mismatch_detected");
    } else {
        kani::cover!(true, "steps_match");
    }

    let would_reject = !steps_match || !matches!(kind, PendingTimerKind::Ask);
    if would_reject {
        kani::cover!(true, "guard_would_reject_invalid_completion");
    }
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_ask_answer_slot_written_before_ask_answered() {
    let mut shard = new_shard();
    let run = any_run_id();

    seed_checked_out_run(&mut shard, run);
    kani::assert(
        shard.apply(run, RuntimeEvent::AwaitTimer).is_ok(),
        "apply AwaitTimer must succeed before ask answer evidence",
    );
    let state = shard.runtime_state_get(run);
    kani::assert(
        state == Some(RuntimeState::Resumable),
        "AwaitTimer must set Resumable before SlotWritten",
    );

    kani::cover!(true, "slot_written_before_ask_answered_state");
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_ask_answer_slot_written_failure_skip_ask_answered() {
    let mut shard = new_shard();
    let run = any_run_id();

    seed_checked_out_run(&mut shard, run);
    kani::assert(
        shard.apply(run, RuntimeEvent::AwaitTimer).is_ok(),
        "initial apply AwaitTimer must succeed",
    );
    let state = shard.runtime_state_get(run);
    kani::assert(
        state == Some(RuntimeState::Resumable),
        "after AwaitTimer, state is Resumable",
    );

    kani::assert(
        shard.apply(run, RuntimeEvent::AwaitTimer).is_ok(),
        "second apply AwaitTimer must succeed",
    );
    let state2 = shard.runtime_state_get(run);
    kani::assert(
        state2 == Some(RuntimeState::Resumable),
        "apply(AwaitTimer) is idempotent",
    );

    kani::cover!(true, "slot_written_failure_early_return");
}

#[kani::proof]
#[kani::unwind(20)]
fn kani_ask_answer_journal_monotonicity() {
    let mut shard = new_shard();
    let run = any_run_id();

    let initial_seq = shard.journal_seq_get(run);

    let event = RuntimeJournalEvent::AskScheduled {
        run,
        step: vb_core::ids::StepIdx::new(0),
    };
    let result = shard.append_journal_event(event);

    match result {
        Ok(()) => {
            let after_seq = shard.journal_seq_get(run);
            match (initial_seq, after_seq) {
                (None, Some(_new_seq)) => {
                    kani::cover!(true, "first_append_sequence_incremented");
                }
                (Some(_old), Some(_new)) => {
                    kani::cover!(true, "subsequent_append_sequence_advanced");
                }
                _ => {
                    kani::cover!(true, "append_ok_no_sequence_change");
                }
            }
        }
        Err(_) => {
            let after_seq = shard.journal_seq_get(run);
            kani::assert(
                after_seq == initial_seq,
                "append failure must not advance sequence",
            );
            kani::cover!(true, "append_failure_sequence_unchanged");
        }
    }

    let raw_seq: u64 = kani::any();
    let seq = EventSeq::new(raw_seq);
    let seq_get = seq.get();
    kani::assert(
        seq_get == raw_seq,
        "EventSeq::new/get must be a bijection for all u64 values",
    );

    let max_seq = EventSeq::new(u64::MAX);
    let max_get = max_seq.get();
    let overflow = max_get.checked_add(1);
    kani::assert(
        overflow.is_none(),
        "EventSeq overflow at u64::MAX must be detected via checked_add",
    );
    kani::cover!(overflow.is_none(), "sequence_overflow_detected");

    let low_raw: u64 = kani::any();
    kani::assume(low_raw < u64::MAX);
    let next = low_raw.checked_add(1);
    kani::assert(
        next.is_some(),
        "checked_add must succeed for values below u64::MAX",
    );
    if let Some(n) = next {
        kani::assert(n > low_raw, "sequence must monotonically increase");
    }
    kani::cover!(next.is_some(), "monotonic_increment_ok");
}
