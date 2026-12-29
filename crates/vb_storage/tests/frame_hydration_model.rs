#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseError};
use vb_core::value::{SlotValue, Taint};
use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    RecoveryError, RecoveryHydration, hydrate_run_frame, hydrate_run_frame_from_events,
    recover_raw_runtime_frame_seed_from_events, summarize_recovery_events,
};
use vb_storage::{
    EventSeq, JournalEvent, RunSnapshot, SLOT_WRITTEN_EXTRA_PREFIX, encode_slot_written_extra,
};

type Check<T = ()> = Result<T, TestCaseError>;
type Columns<'a> = [&'a str; 31];

const MODEL_ROWS: &str = include_str!("fixtures/frame_hydration.txt");

fn expected_prefixes(case: &str) -> Check<usize> {
    Ok(match case {
        "succeeded" | "failed" | "missing-slot" | "invalid-slot" | "legacy-extra"
        | "corrupt-taint" | "waiting" | "asking" | "tainted-slot" | "pending-action" => 2,
        "overwrite-slot" | "completed-action" | "pc-selection" => 3,
        "running" | "zero-steps" => 1,
        other => return Err(TestCaseError::fail(format!("unknown model case {other}"))),
    })
}

fn parse_step(value: &str) -> Check<StepIdx> {
    Ok(StepIdx::new(value.parse()?))
}

fn parse_slot(value: &str) -> Check<SlotIdx> {
    Ok(SlotIdx::new(value.parse()?))
}

fn parse_taint(value: &str) -> Check<Taint> {
    Ok(match value {
        "Clean" => Taint::Clean,
        "DerivedFromSecret" => Taint::DerivedFromSecret,
        "Secret" => Taint::Secret,
        "Random" => Taint::Random,
        "TimeDependent" => Taint::TimeDependent,
        _ => return Err(TestCaseError::fail(format!("unknown model taint {value}"))),
    })
}

fn decode_journal(code: &str, run: RunId) -> Check<Vec<JournalEvent>> {
    code.split(',')
        .enumerate()
        .map(|(index, token)| {
            let seq = EventSeq::new(
                u64::try_from(index)?
                    .checked_add(1)
                    .ok_or_else(|| TestCaseError::fail("event index overflow"))?,
            );
            let mut chars = token.chars();
            let kind = chars
                .next()
                .ok_or_else(|| TestCaseError::fail("empty journal token"))?;
            let rest = chars.as_str();
            Ok(match kind {
                'S' | 'Y' | 'F' | 'W' | 'A' | 'X' | 'D' => {
                    prop_assert_eq!(token.len(), 2, "step event token {}", token);
                    let step = parse_step(rest)?;
                    match kind {
                        'S' => JournalEvent::StepStarted {
                            run,
                            seq,
                            step,
                            attempt: 1,
                        },
                        'Y' => JournalEvent::StepSucceeded {
                            run,
                            seq,
                            step,
                            output: SlotIdx::new(0),
                        },
                        'F' => JournalEvent::StepFailed {
                            run,
                            seq,
                            step,
                            attempt: 1,
                        },
                        'W' => JournalEvent::WaitScheduledEvent {
                            run,
                            seq,
                            step,
                            attempt: 1,
                        },
                        'A' => JournalEvent::AskScheduledEvent {
                            run,
                            seq,
                            step,
                            attempt: 1,
                        },
                        'X' => JournalEvent::ActionScheduled {
                            run,
                            seq,
                            step,
                            action: ActionId::new(0),
                            attempt: 1,
                        },
                        'D' => JournalEvent::ActionCompletedEvent {
                            run,
                            seq,
                            step,
                            action: ActionId::new(0),
                            attempt: 1,
                        },
                        _ => return Err(TestCaseError::fail("unexpected step code")),
                    }
                }
                kind @ ('V' | 'M' | 'B' | 'L' | 'C') => {
                    let (slot_text, value_text) = match rest.split_once('=') {
                        Some((slot, value)) => (slot, Some(value)),
                        None => (rest, None),
                    };
                    let slot = parse_slot(slot_text)?;
                    let (value, extra) = match (kind, value_text) {
                        ('V', Some(encoded)) => {
                            let (number, taint) = encoded.split_once('=').ok_or_else(|| {
                                TestCaseError::fail("slot-write token needs value and taint")
                            })?;
                            let value = SlotValue::I64(
                                7_i64
                                    .checked_add(number.parse()?)
                                    .ok_or_else(|| TestCaseError::fail("slot value overflow"))?,
                            );
                            let extra = encode_slot_written_extra(parse_taint(taint)?, None)
                                .map_err(|error| {
                                    TestCaseError::fail(format!("encoding slot taint: {error:?}"))
                                })?;
                            (Some(postcard::to_allocvec(&value)?), Some(extra))
                        }
                        ('L', Some(_)) => (
                            Some(postcard::to_allocvec(&SlotValue::I64(8))?),
                            Some(vec![1, 2, 3, 4]),
                        ),
                        ('M', None) => (None, None),
                        ('B', None) => (Some(vec![0xff]), None),
                        ('C', Some(_)) => {
                            let mut extra = SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
                            extra.push(0xff);
                            (
                                Some(postcard::to_allocvec(&SlotValue::I64(8))?),
                                Some(extra),
                            )
                        }
                        _ => {
                            return Err(TestCaseError::fail(format!(
                                "invalid slot event token {token}"
                            )));
                        }
                    };
                    JournalEvent::SlotWrittenEvent {
                        run,
                        seq,
                        slot,
                        value,
                        extra,
                        attempt: 1,
                    }
                }
                other => {
                    return Err(TestCaseError::fail(format!(
                        "unknown journal event code {other}"
                    )));
                }
            })
        })
        .collect()
}

fn seed_state_name(state: vb_storage::recovery::RecoveredStepState) -> Check<&'static str> {
    use vb_storage::recovery::RecoveredStepState as S;
    Ok(match state {
        S::Running => "Running",
        S::Succeeded => "Succeeded",
        S::Failed => "Failed",
        S::Waiting => "Waiting",
        S::Asking => "Asking",
        other => {
            return Err(TestCaseError::fail(format!(
                "unmodeled seed state {other:?}"
            )));
        }
    })
}

fn frame_state_name(state: vb_core::StepState) -> Check<&'static str> {
    use vb_core::StepState as S;
    Ok(match state {
        S::Pending => "Pending",
        S::Running => "Running",
        S::Succeeded => "Succeeded",
        S::Failed => "Failed",
        S::Skipped => "Skipped",
        S::Waiting => "Waiting",
        S::Asking => "Asking",
        S::Cancelled => "Cancelled",
        other => {
            return Err(TestCaseError::fail(format!(
                "unmodeled frame state {other:?}"
            )));
        }
    })
}

fn taint_name(taint: Taint) -> Check<&'static str> {
    Ok(match taint {
        Taint::Clean => "Clean",
        Taint::DerivedFromSecret => "DerivedFromSecret",
        Taint::Secret => "Secret",
        Taint::Random => "Random",
        Taint::TimeDependent => "TimeDependent",
        other => return Err(TestCaseError::fail(format!("unmodeled taint {other:?}"))),
    })
}

fn slot_value_name(value: Option<SlotValue>, taint: Taint) -> Check<String> {
    Ok(match value {
        Some(SlotValue::I64(value)) => format!("I64:{value}@{}", taint_name(taint)?),
        None => format!("E@{}", taint_name(taint)?),
        Some(other) => {
            return Err(TestCaseError::fail(format!(
                "model only emits I64 slots, got {other:?}"
            )));
        }
    })
}

fn compare_seed(columns: &Columns<'_>, events: &[JournalEvent]) -> Check {
    let run = RunId::new(1);
    match recover_raw_runtime_frame_seed_from_events(events) {
        Ok(seed) => {
            prop_assert_eq!(columns[3], "Ok");
            prop_assert_eq!(columns[4], seed.step_count.to_string());
            prop_assert_eq!(columns[5], seed.slot_count.to_string());
            prop_assert_eq!(columns[6], seed.first_step.get().to_string());
            prop_assert_eq!(columns[7], seed.pc.get().to_string());
            let states = (0..seed.step_count)
                .map(|step| {
                    seed.steps
                        .iter()
                        .find(|entry| entry.step == StepIdx::new(step))
                        .map_or(Ok("Pending"), |entry| seed_state_name(entry.state))
                })
                .collect::<Check<Vec<_>>>()?
                .join(",");
            prop_assert_eq!(columns[8], states);
            let slots = (0..seed.slot_count)
                .map(|slot| {
                    seed.slots
                        .iter()
                        .find(|entry| entry.slot == SlotIdx::new(slot))
                        .map_or_else(
                            || Ok("E@Clean".to_owned()),
                            |entry| slot_value_name(Some(entry.value), entry.taint),
                        )
                })
                .collect::<Check<Vec<_>>>()?
                .join(",");
            prop_assert_eq!(columns[9], slots);
            prop_assert_eq!(
                columns[10],
                format!(
                    "{}{}{}{}",
                    u8::from(seed.unsupported.slot_values),
                    u8::from(seed.unsupported.slot_taint),
                    u8::from(seed.unsupported.action_payloads),
                    u8::from(seed.unsupported.pending_actions)
                )
            );
        }
        Err(RecoveryError::CorruptSlotTaint { .. }) => {
            prop_assert_eq!(columns[3], "CorruptSlotTaint");
            prop_assert_eq!(columns.get(4..=10), Some(["-"; 7].as_slice()));
        }
        Err(error) => {
            return Err(TestCaseError::fail(format!(
                "unexpected seed replay result for {run:?}: {error:?}"
            )));
        }
    }
    Ok(())
}

fn compare_summary(columns: &Columns<'_>, events: &[JournalEvent]) -> Check {
    let RecoveryHydration::Summary(summary) = summarize_recovery_events(events)? else {
        return Err(TestCaseError::fail(
            "summary API returned an unexpected seed product",
        ));
    };
    prop_assert_eq!(columns[11], summary.steps_started.to_string());
    prop_assert_eq!(columns[12], summary.steps_succeeded.to_string());
    prop_assert_eq!(columns[13], summary.actions_scheduled.to_string());
    prop_assert_eq!(columns[14], summary.actions_resolved.to_string());
    prop_assert_eq!(columns[15], summary.suspensions.to_string());
    prop_assert_eq!(columns[16], summary.slots_written.to_string());
    Ok(())
}

fn compare_raw_hydration(columns: &Columns<'_>, events: &[JournalEvent], run: RunId) -> Check {
    let Err(error) = hydrate_run_frame_from_events(events, run) else {
        return Err(TestCaseError::fail(
            "frame-only event history lacks authoritative run state",
        ));
    };
    match error {
        RecoveryError::UnsupportedFrameSeed { reason, .. } => {
            prop_assert_eq!(columns[17], "Err");
            prop_assert_eq!(columns[18], reason);
        }
        RecoveryError::CorruptSlotTaint { .. } => {
            prop_assert_eq!(columns[17], "Err");
            prop_assert_eq!(columns[18], "CorruptSlotTaint");
        }
        RecoveryError::ReplayDivergence { detail, .. }
            if detail == "derived step_count is zero" =>
        {
            prop_assert_eq!(columns[17], "Err");
            prop_assert_eq!(columns[18], "ReplayDivergence:zero_steps");
        }
        error => {
            return Err(TestCaseError::fail(format!(
                "unexpected raw frame hydration result: {error:?}"
            )));
        }
    }
    Ok(())
}

fn compare_tail_hydration(columns: &Columns<'_>, events: &[JournalEvent], run: RunId) -> Check {
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    };
    match hydrate_run_frame(&snapshot, events, run) {
        Ok(frame) => {
            prop_assert_eq!(columns[19], "Ok");
            prop_assert_eq!(columns[20], "-");
            prop_assert_eq!(columns[21], "1");
            prop_assert_eq!(columns[22], frame.step_count().to_string());
            prop_assert_eq!(columns[23], frame.slot_count().to_string());
            prop_assert_eq!(columns[24], frame.pc().get().to_string());
            prop_assert_eq!(columns[25], frame.executed().to_string());
            prop_assert_eq!(columns[26], frame.parallel_in_flight().to_string());
            prop_assert_eq!(columns[27], frame.max_parallel_in_flight().to_string());
            prop_assert_eq!(columns[28], frame.written_slot_count().to_string());
            let states = frame
                .states_snapshot()
                .into_iter()
                .map(frame_state_name)
                .collect::<Check<Vec<_>>>()?
                .join(",");
            prop_assert_eq!(columns[29], states);
            let values = frame.slots_snapshot();
            let taints = frame.taint_snapshot();
            let slots = values
                .into_iter()
                .zip(taints)
                .map(|(value, taint)| slot_value_name(value, taint))
                .collect::<Check<Vec<_>>>()?
                .join(",");
            prop_assert_eq!(columns[30], slots);
        }
        Err(error) => {
            prop_assert_eq!(
                columns[19],
                "Err",
                "{} {}: {:?}",
                columns[0],
                columns[1],
                error
            );
            prop_assert_eq!(columns.get(21..=30), Some(["-"; 10].as_slice()));
            let expected = columns[20];
            match (expected, error) {
                ("pending_timers", RecoveryError::UnsupportedFrameSeed { reason, .. })
                | ("pending_asks", RecoveryError::UnsupportedFrameSeed { reason, .. })
                | ("pending_actions", RecoveryError::UnsupportedFrameSeed { reason, .. })
                | ("slot_values", RecoveryError::UnsupportedFrameSeed { reason, .. }) => {
                    prop_assert_eq!(reason, expected)
                }
                ("slot_value", RecoveryError::ReplayDivergence { detail, .. }) => {
                    prop_assert!(detail.contains("slot value decode failed"))
                }
                ("zero_steps", RecoveryError::ReplayDivergence { detail, .. }) => {
                    prop_assert_eq!(detail, "derived step_count is zero")
                }
                ("CorruptSlotTaint", RecoveryError::CorruptSlotTaint { .. }) => {}
                ("parallel", RecoveryError::ReplayDivergence { detail, .. }) => {
                    prop_assert_eq!(detail, "parallel_in_flight overflow")
                }
                (code, error) => {
                    return Err(TestCaseError::fail(format!(
                        "tail model error {code} disagrees with shipping result {error:?}"
                    )));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn frame_hydration_model_replays_tlc_seeds() -> Check {
    let fixture: Vec<_> = MODEL_ROWS.lines().filter(|line| !line.is_empty()).collect();
    prop_assert!(!fixture.is_empty(), "TLC fixture is empty");
    prop_assert!(
        fixture
            .windows(2)
            .all(|pair| matches!(pair, [a, b] if a < b)),
        "fixture must be unique and LC_ALL=C sorted"
    );

    let mut case_prefixes: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    let mut event_codes = BTreeSet::new();
    for line in fixture {
        let columns: Columns<'_> = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| TestCaseError::fail(format!("malformed TLC transition row: {line}")))?;
        let case = columns[0];
        let prefix = columns[1].parse::<usize>()?;
        case_prefixes.entry(case).or_default().insert(prefix);
        for event in columns[2].split(',') {
            if !event.is_empty() && event != "-" {
                event_codes.insert(
                    event
                        .chars()
                        .next()
                        .ok_or_else(|| TestCaseError::fail("empty event code"))?,
                );
            }
        }
        let run = RunId::new(1);
        let events = decode_journal(columns[2], run)?;
        prop_assert_eq!(
            events.len(),
            prefix,
            "journal is not the emitted prefix for {}",
            case
        );
        compare_seed(&columns, &events)?;
        compare_summary(&columns, &events)?;
        compare_raw_hydration(&columns, &events, run)?;
        compare_tail_hydration(&columns, &events, run)?;
    }

    let expected_cases = [
        "running",
        "succeeded",
        "failed",
        "pc-selection",
        "tainted-slot",
        "overwrite-slot",
        "missing-slot",
        "invalid-slot",
        "legacy-extra",
        "corrupt-taint",
        "waiting",
        "asking",
        "pending-action",
        "completed-action",
        "zero-steps",
    ];
    prop_assert_eq!(
        case_prefixes.keys().copied().collect::<BTreeSet<_>>(),
        expected_cases.into_iter().collect::<BTreeSet<_>>()
    );
    for (case, prefixes) in case_prefixes {
        prop_assert_eq!(
            prefixes,
            (1..=expected_prefixes(case)?).collect::<BTreeSet<_>>(),
            "incomplete prefix history for {}",
            case
        );
    }
    prop_assert_eq!(
        event_codes,
        ['A', 'B', 'C', 'D', 'F', 'L', 'M', 'S', 'V', 'W', 'X', 'Y']
            .into_iter()
            .collect::<BTreeSet<_>>()
    );
    Ok(())
}
