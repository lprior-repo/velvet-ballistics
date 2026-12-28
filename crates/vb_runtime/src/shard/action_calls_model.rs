//! Replays every history of `specs/tla/ActionCalls.tla` with the production key, retry
//! and count functions.
use super::fencing::FencingTokens;
use crate::recovery::recover_issued as issued_in;
use vb_core::action::{
    ActionTicket, action_ticket_has_valid_key, compute_action_idempotency_key,
    compute_step_action_key,
};
use vb_core::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::JournalEvent;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const ROWS: &str = include_str!("../../tests/fixtures/action_calls.txt");
const RUN: RunId = RunId::new(71);

struct Row<'a> {
    calls: Vec<&'a str>,
    classes: Vec<usize>,
    tickets: u64,
    cost: u64,
}

fn row(line: &str) -> TestResult<Row<'_>> {
    let mut fields = line.split('|');
    let mut field = || fields.next().ok_or("short row");
    let (calls, classes) = (field()?, field()?);
    Ok(Row {
        calls: calls.split(',').collect(),
        classes: classes
            .split(',')
            .map(str::parse)
            .collect::<Result<_, _>>()?,
        tickets: field()?.parse()?,
        cost: field()?.parse()?,
    })
}

/// The ticket the engine makes for a call before the shard looks at earlier attempts.
fn fresh(call: &str) -> TestResult<ActionTicket> {
    let numbers = call.trim_end_matches(['o', 'n']);
    let mut parts = numbers.split('.');
    let mut part = || parts.next().ok_or("short call");
    let (step, seq, attempt) = (part()?.parse()?, part()?.parse()?, part()?.parse()?);
    let (step, seq, action) = (StepIdx::new(step), SeqNo::new(seq), ActionId::new(3));
    let idempotency_key = if call.ends_with('o') {
        compute_action_idempotency_key(RUN, 1, seq, action)
    } else {
        compute_step_action_key(RUN, 1, step, seq, action)
    };
    Ok(ActionTicket {
        run: RUN,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt,
        idempotency_key,
        capacity: 2,
        fencing_token: 0,
    })
}

fn scheduled(ticket: ActionTicket) -> JournalEvent {
    JournalEvent::ActionScheduledTicket {
        run: RUN,
        seq: vb_storage::EventSeq::new(1),
        ticket,
        input: SlotIdx::ZERO,
        output: SlotIdx::ZERO,
        action_abi_digest: WorkflowDigest::from_bytes([1; 32]),
    }
}

/// Issues the calls of one history. With `restart` the shard is built again from the
/// journal before every ticket.
fn issue(row: &Row<'_>, restart: bool) -> TestResult<(Vec<ActionTicket>, FencingTokens)> {
    let mut tokens = FencingTokens::new();
    let mut journal: Vec<ActionTicket> = Vec::new();
    for call in &row.calls {
        let next = fresh(call)?;
        if restart {
            let events: Vec<_> = journal.iter().copied().map(scheduled).collect();
            tokens = FencingTokens::new();
            tokens.restore_issued(RUN, issued_in(&events));
        }
        if next.attempt > 1 {
            // A retry of any release is made by this one, in the form it uses now.
            tokens.remember_failed(*journal.last().ok_or("retry without a call")?)?;
        }
        let made = if next.attempt > 1 {
            compute_step_action_key(RUN, 1, next.step, next.seq, next.action)
        } else {
            next.idempotency_key
        };
        let next = ActionTicket {
            idempotency_key: made,
            ..next
        };
        let ticket = ActionTicket {
            idempotency_key: tokens.retried_key(&next),
            ..next
        };
        tokens.count_issue(&ticket);
        journal.push(ticket);
    }
    Ok((journal, tokens))
}

#[test]
fn action_calls_replay_tlc_histories() -> TestResult {
    let mut rows = 0;
    for line in ROWS.lines() {
        let row = row(line)?;
        for restart in [false, true] {
            let (journal, tokens) = issue(&row, restart)?;
            let classes: Vec<usize> = journal
                .iter()
                .map(|ticket| {
                    journal
                        .iter()
                        .position(|first| first.idempotency_key == ticket.idempotency_key)
                        .map_or(0, |index| index + 1)
                })
                .collect();
            assert_eq!(classes, row.classes, "{line}, restart {restart}");
            let last = journal.last().ok_or("empty history")?;
            // Counting the pending ticket once more after a restart changes nothing.
            let issued = tokens.issued_with(last);
            assert_eq!(
                (issued.tickets, issued.cost),
                (row.tickets, row.cost),
                "{line}, restart {restart}"
            );
            assert!(journal.iter().copied().all(action_ticket_has_valid_key));
        }
        rows += 1;
    }
    assert_eq!(rows, 74);
    Ok(())
}
