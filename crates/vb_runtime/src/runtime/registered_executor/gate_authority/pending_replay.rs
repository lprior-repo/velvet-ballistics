use super::{ExecutorError, PendingTicket, RegisteredExecutionError, advance_pending_ticket};
use vb_core::{
    ActionId, ActionTicket, RunId, SlotIdx, StepIdx, WorkflowDigest, ids::SeqNo, value::Taint,
};
use vb_storage::{DurableActionOutcome, EventSeq, JournalEvent};

const ROWS: &str = include_str!("../../../../tests/fixtures/pending_ticket.txt");
const OPENING: u64 = 5;

fn ticket(id: u16) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(3),
        seq: SeqNo::new(u64::from(id)),
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: id,
        idempotency_key: 0,
        capacity: 2,
        fencing_token: 0,
    }
}

fn slot(id: u16) -> Option<PendingTicket> {
    (id != 0).then(|| (ticket(id), u64::from(id)))
}

fn event(op: &str, id: u16) -> Result<JournalEvent, String> {
    let ticket = ticket(id);
    let run = ticket.run;
    let seq = EventSeq::new(match op {
        "LateSchedule" | "LateComplete" => OPENING,
        "Schedule" | "EarlyFail" | "WrongRun" | "WrongAction" => u64::from(id),
        _ => OPENING - 1,
    });
    let output = SlotIdx::new(1);
    let action_abi_digest = WorkflowDigest::from_bytes([1; 32]);
    Ok(match op {
        "Schedule" | "LateSchedule" | "WrongRun" | "WrongAction" => {
            JournalEvent::ActionScheduledTicket {
                run: if op == "WrongRun" { RunId::new(2) } else { run },
                seq,
                ticket: if op == "WrongAction" {
                    ActionTicket {
                        action: ActionId::new(8),
                        ..ticket
                    }
                } else {
                    ticket
                },
                input: SlotIdx::new(0),
                output,
                action_abi_digest,
            }
        }
        "Complete" | "LateComplete" => JournalEvent::ActionCompletedEnvelope {
            run,
            seq,
            ticket,
            output,
            outcome: DurableActionOutcome::Ready,
            value: vec![42],
            encoded_len: 1,
            taint: Taint::Clean,
            value_digest: [0; 32],
            action_abi_digest,
        },
        "Abandon" => JournalEvent::ActionAbandoned { run, seq, ticket },
        "Fail" | "EarlyFail" => JournalEvent::ActionFailedEvent {
            run,
            seq,
            step: ticket.step,
            action: ticket.action,
            attempt: ticket.attempt,
        },
        _ => return Err(format!("unknown pending operation {op}")),
    })
}

#[test]
fn pending_ticket_replays_tlc_scan() -> Result<(), Box<dyn std::error::Error>> {
    let mut seen = std::collections::BTreeSet::new();
    for row in ROWS.lines() {
        let fields: Vec<_> = row.split('|').collect();
        let [before, op, id, after, result] = fields[..] else {
            return Err(row.into());
        };
        check_condition!(seen.insert((before, op, id)), "duplicate edge {row}");
        let mut pending = slot(before.parse()?);
        let event = event(op, id.parse()?)?;
        let actual = advance_pending_ticket(&mut pending, &event, OPENING, ActionId::new(7));
        let status = match actual {
            Ok(()) => "Ok",
            Err(RegisteredExecutionError::Executor(ExecutorError::Unauthorized)) => "Refused",
            Err(error) => return Err(error.into()),
        };
        check_assert_eq!(status, result, "{row}");
        check_assert_eq!(pending, slot(after.parse()?), "{row}");
    }
    check_assert_eq!(seen.len(), 54);
    Ok(())
}
