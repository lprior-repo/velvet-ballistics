#![forbid(unsafe_code)]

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

fn step_for_key(key: usize) -> StepIdx {
    StepIdx::new(u16::try_from(key + 1).expect("two model keys fit u16"))
}

fn ticket_for_key(key: usize) -> ActionTicket {
    let run = run_id();
    let action = action_id();
    let step = step_for_key(key);
    let seq = SeqNo::new(u64::try_from(key + 1).expect("two model keys fit u64"));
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

fn event(kind: EventKind, key: usize, position: usize) -> JournalEvent {
    let run = run_id();
    let seq = EventSeq::new(u64::try_from(position).expect("at most four events"));
    let action = action_id();
    let step = step_for_key(key);
    let ticket = ticket_for_key(key);
    match kind {
        EventKind::Scheduled => JournalEvent::ActionScheduledTicket {
            run,
            seq,
            ticket,
            input: SlotIdx::new(u16::try_from(key).expect("two model keys fit u16")),
            output: SlotIdx::new(u16::try_from(key + 1).expect("two model keys fit u16")),
            action_abi_digest: workflow_digest(),
        },
        EventKind::CompleteA | EventKind::CompleteB => {
            let value = match kind {
                EventKind::CompleteA => vec![b'A'],
                EventKind::CompleteB => vec![b'B'],
                EventKind::Scheduled | EventKind::Failed => unreachable!(),
            };
            JournalEvent::ActionCompletedEnvelope {
                run,
                seq,
                ticket,
                output: SlotIdx::new(u16::try_from(key + 1).expect("two model keys fit u16")),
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
    for key in 0..2 {
        let action = action_id();
        let step = step_for_key(key);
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

fn model_row(events: &[(usize, EventKind)]) -> String {
    let mut journal_code = String::with_capacity(events.len() * 2);
    let inputs: Vec<_> = events
        .iter()
        .enumerate()
        .map(|(position, &(key, kind))| {
            journal_code.push(char::from(
                b'0' + u8::try_from(key).expect("two model keys"),
            ));
            journal_code.push(kind.code());
            event(kind, key, position)
        })
        .collect();

    let mut decisions = String::with_capacity(events.len());
    let mut last_successful_state = tracker_projection(&ActionReplayTracker::new());
    let mut refusal = None;
    let mut outcome = "Complete";
    for prefix_len in 0..=events.len() {
        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(
            &inputs[..prefix_len],
            &mut tracker,
            &[(action_id(), workflow_digest())],
        );
        let state = tracker_projection(&tracker);
        match result {
            Ok(replayed) => {
                assert_eq!(replayed, inputs[..prefix_len]);
                assert!(
                    refusal.is_none(),
                    "replay accepted a longer prefix after refusing"
                );
                if prefix_len > 0 {
                    let kind = events[prefix_len - 1].1;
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
            Err(RecoveryError::NonIdempotentActionBlocked { .. }) => {
                assert_eq!(
                    state, last_successful_state,
                    "non-idempotent refusal mutated tracker"
                );
                outcome = "NonIdempotentActionBlocked";
                if let Some(code) = refusal {
                    assert_eq!(code, 'N');
                } else {
                    decisions.push('N');
                    refusal = Some('N');
                }
            }
            Err(RecoveryError::ReplayDivergence { .. }) => {
                assert_eq!(
                    state, last_successful_state,
                    "divergence refusal mutated tracker"
                );
                outcome = "ReplayDivergence";
                if let Some(code) = refusal {
                    assert_eq!(code, 'V');
                } else {
                    decisions.push('V');
                    refusal = Some('V');
                }
            }
            Err(error) => panic!("unexpected replay result: {error:?}"),
        }
    }
    decisions.extend(std::iter::repeat('-').take(events.len() - decisions.len()));
    assert_eq!(decisions.len(), events.len());
    format!("{journal_code}|{decisions}|{last_successful_state}|{outcome}")
}

fn decode_event(value: usize) -> (usize, EventKind) {
    let key = value / EventKind::ALL.len();
    let kind = EventKind::ALL[value % EventKind::ALL.len()];
    (key, kind)
}

fn expected_model_rows() -> Vec<String> {
    let mut rows = Vec::new();
    rows.push(model_row(&[]));
    for length in 1..=4 {
        let count = 8usize.pow(u32::try_from(length).expect("length <= 4"));
        for encoded in 0..count {
            let mut rest = encoded;
            let mut events = Vec::with_capacity(length);
            for _ in 0..length {
                events.push(decode_event(rest % 8));
                rest /= 8;
            }
            rows.push(model_row(&events));
        }
    }
    rows.sort_unstable();
    rows
}

#[test]
fn recovery_replay_model_compares_all_tlc_prefixes() {
    let fixture: Vec<_> = MODEL_ROWS.lines().map(str::to_owned).collect();
    let mut sorted_fixture = fixture.clone();
    sorted_fixture.sort_unstable();
    assert_eq!(fixture, sorted_fixture, "fixture must be LC_ALL=C sorted");
    assert!(
        fixture.windows(2).all(|pair| pair[0] != pair[1]),
        "fixture has duplicate rows"
    );
    let event_codes: std::collections::HashSet<_> = fixture
        .iter()
        .flat_map(|row| {
            row.split_once('|')
                .expect("validated fixture row has a journal field")
                .0
                .as_bytes()
                .chunks_exact(2)
                .map(|code| [code[0], code[1]])
        })
        .collect();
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
    let expected = expected_model_rows();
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
