// A client was told these were accepted. When the shard then drops one, the
// trace of the run says so.
use super::{RunId, Shard, ShardCommand, SlotIdx, SlotValue, small_config};
use crate::journal::VolatileRuntimeJournal;
use crate::shard::{AskAnswer, AskTicket};
use std::sync::Arc;
use vb_core::action::{ActionFailureCode, ActionOutputReady, ActionTicket};
use vb_core::ids::{ActionId, SeqNo, StepIdx};
use vb_core::value::Taint;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(50_977);

const TICKET: ActionTicket = ActionTicket {
    run: RUN,
    step: StepIdx::ZERO,
    seq: SeqNo::ZERO,
    action: ActionId::new(1),
    run_attempt: 1,
    attempt: 1,
    idempotency_key: 1,
    capacity: 1,
    fencing_token: 1,
};

fn late_commands() -> [(&'static str, ShardCommand); 4] {
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(1),
        taint: Taint::Clean,
        encoded_len: 1,
    };
    let ask = AskTicket {
        run: RUN,
        ask_step: StepIdx::ZERO,
        resume_step: StepIdx::new(1),
        answer_slot: SlotIdx::ZERO,
        boundary_seq: vb_storage::EventSeq::new(1),
    };
    let answer = AskAnswer::new(ask, SlotIdx::ZERO, SlotValue::I64(1), Taint::Clean);
    [
        ("cancel", ShardCommand::IpcCancel { run: RUN }),
        (
            "complete",
            ShardCommand::IpcActionCompleted {
                ticket: TICKET,
                output,
            },
        ),
        (
            "fail",
            ShardCommand::IpcActionFailed {
                ticket: TICKET,
                failure: ActionFailureCode::Timeout.into(),
            },
        ),
        ("answer", ShardCommand::IpcAskAnswered { answer }),
    ]
}

#[test]
fn a_dropped_command_shows_in_the_trace_of_its_run() -> Check {
    for finished in [false, true] {
        for (name, command) in late_commands() {
            let journal = Arc::new(VolatileRuntimeJournal::new());
            let mut shard = Shard::new_with_journal(small_config(), journal)?;
            if finished {
                shard.checked_out_run_insert(RUN)?;
                shard.terminal_runs_insert(RUN)?;
            }
            shard.enqueue(command)?;
            check_assert_eq!(shard.tick(), Ok(true), "{name}");
            let trace = shard.trace_ring();
            let seen = trace.snapshot_for_run(RUN, trace.capacity());
            check_assert_eq!(seen.len(), 1, "{name}, run finished: {finished}");
        }
    }
    Ok(())
}
