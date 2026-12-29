#![forbid(unsafe_code)]

mod owned_rows;
use super::core::replay_events;
use crate::recovery::types::ActionReplayTracker;
use crate::recovery::types::RecoveryError;
use crate::{DurableActionOutcome, EventSeq, JournalEvent};
use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::{ActionId, RunId, SeqNo, SlotIdx, StepIdx, Taint, WorkflowDigest};

const MODEL_ROWS: &str = include_str!("../../../tests/fixtures/recovery_replay.txt");

#[derive(Clone, Copy)]
enum EventKind {
    Scheduled,
    CompleteA,
    CompleteB,
    Failed,
}

impl EventKind {
    const ALL: [Self; 4] = [
        Self::Scheduled,
        Self::CompleteA,
        Self::CompleteB,
        Self::Failed,
    ];

    const fn code(self) -> char {
        match self {
            Self::Scheduled => 'S',
            Self::CompleteA => 'A',
            Self::CompleteB => 'B',
            Self::Failed => 'F',
        }
    }
}

fn run_id() -> RunId {
    RunId::new(1)
}

fn action_id() -> ActionId {
    ActionId::new(1)
}

fn workflow_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0xA1; 32])
}

#[derive(Clone, Copy)]
enum Key {
    First,
    Second,
}

impl Key {
    const ALL: [Self; 2] = [Self::First, Self::Second];

    fn slots(self) -> (char, u16, u16) {
        match self {
            Self::First => ('0', 0, 1),
            Self::Second => ('1', 1, 2),
        }
    }
}

fn ticket_for_step(step: StepIdx) -> ActionTicket {
    let run = run_id();
    let action = action_id();
    let seq = SeqNo::new(u64::from(step.get()));
    ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
        capacity: 1,
        fencing_token: 0,
    }
}

fn event(kind: EventKind, key: Key, position: u64) -> JournalEvent {
    let run = run_id();
    let seq = EventSeq::new(position);
    let action = action_id();
    let (_, input, output) = key.slots();
    let step = StepIdx::new(output);
    let ticket = ticket_for_step(step);
    match kind {
        EventKind::Scheduled => JournalEvent::ActionScheduledTicket {
            run,
            seq,
            ticket,
            input: SlotIdx::new(input),
            output: SlotIdx::new(output),
            action_abi_digest: workflow_digest(),
        },
        EventKind::CompleteA | EventKind::CompleteB => {
            let value = vec![if matches!(kind, EventKind::CompleteA) {
                b'A'
            } else {
                b'B'
            }];
            JournalEvent::ActionCompletedEnvelope {
                run,
                seq,
                ticket,
                output: SlotIdx::new(output),
                outcome: DurableActionOutcome::Ready,
                encoded_len: 1,
                value_digest: if matches!(kind, EventKind::CompleteB) {
                    [0; 32]
                } else {
                    *blake3::hash(&value).as_bytes()
                },
                value,
                taint: Taint::Clean,
                action_abi_digest: workflow_digest(),
            }
        }
        EventKind::Failed => JournalEvent::ActionFailedEvent {
            run,
            seq,
            step,
            action,
            attempt: 1,
        },
    }
}

fn tracker_projection(tracker: &ActionReplayTracker) -> String {
    let mut state = String::with_capacity(8);
    for key in Key::ALL {
        let action = action_id();
        let step = StepIdx::new(key.slots().2);
        state.push(if tracker.scheduled_slots(action, step).is_some() {
            '1'
        } else {
            '0'
        });
        state.push(if tracker.has_completed(action, step) {
            'C'
        } else if tracker.has_failed(action, step) {
            'F'
        } else {
            'O'
        });
    }
    state
}

type Check<T> = Result<T, String>;

fn model_row(events: &[(Key, EventKind)]) -> Check<String> {
    let mut journal_code = String::new();
    let mut inputs = Vec::with_capacity(events.len());
    let mut decisions = String::with_capacity(events.len());
    let mut last_successful_state = tracker_projection(&ActionReplayTracker::new());
    let mut refusal = None;
    let mut outcome = "Complete";
    // Replay the empty prefix first, then grow it by exactly one journal row.
    let additions = (0_u64..)
        .zip(events)
        .map(|(position, &(key, kind))| (key, kind, event(kind, key, position)));
    for addition in std::iter::once(None).chain(additions.map(Some)) {
        let added = addition.map(|(key, kind, row)| {
            journal_code.push(key.slots().0);
            journal_code.push(kind.code());
            inputs.push(row);
            kind
        });
        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&inputs, &mut tracker, &[(action_id(), workflow_digest())]);
        let state = tracker_projection(&tracker);
        match result {
            Ok(replayed) => {
                if replayed != inputs {
                    return Err(format!(
                        "{journal_code}: replay changed rows: {replayed:?} != {inputs:?}"
                    ));
                }
                if refusal.is_some() {
                    return Err(format!(
                        "{journal_code}: replay accepted a longer prefix after refusing"
                    ));
                }
                if let Some(kind) = added {
                    owned_rows::check(&journal_code, &state, &replayed)?;
                    decisions.push(match kind {
                        EventKind::CompleteB => 'V',
                        EventKind::Scheduled | EventKind::CompleteA => {
                            if state == last_successful_state {
                                'D'
                            } else {
                                'A'
                            }
                        }
                        EventKind::Failed => 'A',
                    });
                }
                last_successful_state = state.clone();
            }
            Err(error) => {
                let (code, name) = match error {
                    RecoveryError::NonIdempotentActionBlocked { .. } => {
                        ('N', "NonIdempotentActionBlocked")
                    }
                    RecoveryError::ReplayDivergence { .. } => ('V', "ReplayDivergence"),
                    other => {
                        return Err(format!(
                            "{journal_code}: unexpected replay result: {other:?}"
                        ));
                    }
                };
                if state != last_successful_state {
                    return Err(format!(
                        "{journal_code}: {name} mutated tracker: {state} != {last_successful_state}"
                    ));
                }
                outcome = name;
                if let Some(prior) = refusal {
                    if prior != code {
                        return Err(format!(
                            "{journal_code}: refusal changed from {prior} to {code}"
                        ));
                    }
                } else {
                    decisions.push(code);
                    refusal = Some(code);
                }
            }
        }
    }
    let padding = events
        .len()
        .checked_sub(decisions.len())
        .ok_or("too many decisions")?;
    decisions.extend(std::iter::repeat_n('-', padding));
    if decisions.len() != events.len() {
        return Err(format!("{journal_code}: wrong decision count"));
    }
    Ok(format!(
        "{journal_code}|{decisions}|{last_successful_state}|{outcome}"
    ))
}

fn expected_model_rows() -> Check<Vec<String>> {
    let mut rows = Vec::new();
    let mut pending = vec![Vec::new()];
    while let Some(events) = pending.pop() {
        rows.push(model_row(&events)?);
        if events.len() < 4 {
            for key in Key::ALL {
                for kind in EventKind::ALL {
                    let mut next = events.clone();
                    next.push((key, kind));
                    pending.push(next);
                }
            }
        }
    }
    rows.sort_unstable();
    Ok(rows)
}

#[test]
fn recovery_replay_model_compares_all_tlc_prefixes() -> Check<()> {
    let expected = expected_model_rows()?;
    check_fixture(expected);
    Ok(())
}

fn check_fixture(expected: Vec<String>) {
    let fixture: Vec<_> = MODEL_ROWS.lines().map(str::to_owned).collect();
    let mut sorted_fixture = fixture.clone();
    sorted_fixture.sort_unstable();
    assert_eq!(fixture, sorted_fixture, "fixture must be LC_ALL=C sorted");
    assert!(
        fixture
            .windows(2)
            .all(|pair| matches!(pair, [left, right] if left != right)),
        "fixture has duplicate rows"
    );
    let mut event_codes = std::collections::HashSet::new();
    for row in &fixture {
        let journal = row.split_once('|').map(|(journal, _)| journal);
        assert!(journal.is_some(), "fixture row missing journal field");
        if let Some(journal) = journal {
            let (codes, remainder) = journal.as_bytes().as_chunks::<2>();
            assert!(remainder.is_empty(), "partial event code");
            event_codes.extend(codes.iter().copied());
        }
    }
    for code in [
        *b"0S", *b"0A", *b"0B", *b"0F", *b"1S", *b"1A", *b"1B", *b"1F",
    ] {
        assert!(
            event_codes.contains(&code),
            "fixture omits event code {:?}",
            String::from_utf8_lossy(&code)
        );
    }
    for outcome_code in ["Complete", "NonIdempotentActionBlocked", "ReplayDivergence"] {
        assert!(
            fixture.iter().any(|row| row.ends_with(outcome_code)),
            "fixture omits outcome {outcome_code}"
        );
    }
    for decision in b"ADNV-" {
        assert!(
            fixture.iter().any(|row| {
                row.split_once('|').is_some_and(|(_, rest)| {
                    rest.split_once('|')
                        .is_some_and(|(decisions, _)| decisions.bytes().any(|c| c == *decision))
                })
            }),
            "fixture omits decision code {:?}",
            char::from(*decision)
        );
    }
    assert!(
        fixture.iter().all(|row| {
            let Some((journal, rest)) = row.split_once('|') else {
                return false;
            };
            let Some((decisions, rest)) = rest.split_once('|') else {
                return false;
            };
            let Some((state, outcome)) = rest.split_once('|') else {
                return false;
            };
            journal.len() % 2 == 0
                && journal
                    .chars()
                    .all(|c| matches!(c, '0' | '1' | 'S' | 'A' | 'B' | 'F'))
                && journal.len() <= 8
                && decisions.len() == journal.len() / 2
                && decisions
                    .chars()
                    .all(|c| matches!(c, 'A' | 'D' | 'N' | 'V' | '-'))
                && state.len() == 4
                && state
                    .chars()
                    .all(|c| matches!(c, '0' | '1' | 'O' | 'C' | 'F'))
                && matches!(
                    outcome,
                    "Complete" | "NonIdempotentActionBlocked" | "ReplayDivergence"
                )
        }),
        "fixture contains an unknown or malformed row"
    );

    for state_code in b"OCF" {
        assert!(
            fixture.iter().any(|row| {
                row.split_once('|').is_some_and(|(_, rest)| {
                    rest.split_once('|').is_some_and(|(_, rest)| {
                        rest.split_once('|').is_some_and(|(tracker_state, _)| {
                            tracker_state.bytes().any(|code| code == *state_code)
                        })
                    })
                })
            }),
            "fixture omits tracker state code {:?}",
            char::from(*state_code)
        );
    }
    assert_eq!(
        expected.len(),
        4_681,
        "every bounded event prefix must be projected"
    );
    assert_eq!(
        fixture, expected,
        "shipping replay differs from TLC prefix outcomes"
    );
}
