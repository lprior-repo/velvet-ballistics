#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use vb_core::value::{SlotValue, Taint};
use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    RecoveryError, RecoveryHydration, hydrate_run_frame, hydrate_run_frame_from_events,
    recover_raw_runtime_frame_seed_from_events, summarize_recovery_events,
};
use vb_storage::{
    EventSeq, JournalEvent, RunSnapshot, SLOT_WRITTEN_EXTRA_PREFIX, encode_slot_written_extra,
};

const MODEL_ROWS: &str = include_str!("fixtures/frame_hydration.txt");

fn expected_prefixes(case: &str) -> usize {
    match case {
        "succeeded" | "failed" | "missing-slot" | "invalid-slot" | "legacy-extra"
        | "corrupt-taint" | "waiting" | "asking" | "tainted-slot" | "pending-action" => 2,
        "overwrite-slot" | "completed-action" | "pc-selection" => 3,
        "running" | "zero-steps" => 1,
        other => panic!("unknown model case {other}"),
    }
}

fn parse_step(value: &str) -> StepIdx {
    StepIdx::new(value.parse().expect("bounded model step index"))
}

fn parse_slot(value: &str) -> SlotIdx {
    SlotIdx::new(value.parse().expect("bounded model slot index"))
}

fn parse_taint(value: &str) -> Taint {
    match value {
        "Clean" => Taint::Clean,
        "DerivedFromSecret" => Taint::DerivedFromSecret,
        "Secret" => Taint::Secret,
        "Random" => Taint::Random,
        "TimeDependent" => Taint::TimeDependent,
        _ => panic!("unknown model taint {value}"),
    }
}

fn decode_journal(code: &str, run: RunId) -> Vec<JournalEvent> {
    code.split(',')
        .enumerate()
        .map(|(index, token)| {
            let seq = EventSeq::new(u64::try_from(index + 1).expect("bounded event index"));
            let bytes = token.as_bytes();
            let step_event = |step, kind| match kind {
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
                _ => unreachable!("event kind handled below"),
            };
            match bytes.first().copied().expect("non-empty journal token") as char {
                kind @ ('S' | 'Y' | 'F' | 'W' | 'A' | 'X' | 'D') => {
                    assert_eq!(bytes.len(), 2, "step event token {token}");
                    step_event(parse_step(&token[1..]), kind)
                }
                kind @ ('V' | 'M' | 'B' | 'L' | 'C') => {
                    let rest = &token[1..];
                    let (slot_text, value_text) = match rest.split_once('=') {
                        Some((slot, value)) => (slot, Some(value)),
                        None => (rest, None),
                    };
                    let slot = parse_slot(slot_text);
                    let (value, extra) = match (kind, value_text) {
                        ('V', Some(encoded)) => {
                            let (number, taint) = encoded
                                .split_once('=')
                                .expect("slot-write token has value and taint");
                            let value =
                                SlotValue::I64(7 + number.parse::<i64>().expect("small value"));
                            let extra = encode_slot_written_extra(parse_taint(taint), None)
                                .expect("small taint envelope encodes");
                            (
                                Some(postcard::to_allocvec(&value).expect("small value encodes")),
                                Some(extra),
                            )
                        }
                        ('L', Some(_)) => (
                            Some(
                                postcard::to_allocvec(&SlotValue::I64(8))
                                    .expect("small value encodes"),
                            ),
                            Some(vec![1, 2, 3, 4]),
                        ),
                        ('M', None) => (None, None),
                        ('B', None) => (Some(vec![0xff]), None),
                        ('C', Some(_)) => {
                            let mut extra = SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
                            extra.push(0xff);
                            (
                                Some(
                                    postcard::to_allocvec(&SlotValue::I64(8))
                                        .expect("small value encodes"),
                                ),
                                Some(extra),
                            )
                        }
                        _ => panic!("invalid slot event token {token}"),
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
                other => panic!("unknown journal event code {other}"),
            }
        })
        .collect()
}

fn seed_state_name(state: vb_storage::recovery::RecoveredStepState) -> &'static str {
    use vb_storage::recovery::RecoveredStepState as S;
    match state {
        S::Running => "Running",
        S::Succeeded => "Succeeded",
        S::Failed => "Failed",
        S::Waiting => "Waiting",
        S::Asking => "Asking",
        other => panic!("unmodeled seed state {other:?}"),
    }
}

fn frame_state_name(state: vb_core::StepState) -> &'static str {
    use vb_core::StepState as S;
    match state {
        S::Pending => "Pending",
        S::Running => "Running",
        S::Succeeded => "Succeeded",
        S::Failed => "Failed",
        S::Skipped => "Skipped",
        S::Waiting => "Waiting",
        S::Asking => "Asking",
        S::Cancelled => "Cancelled",
        other => panic!("unmodeled frame state {other:?}"),
    }
}

fn taint_name(taint: Taint) -> &'static str {
    match taint {
        Taint::Clean => "Clean",
        Taint::DerivedFromSecret => "DerivedFromSecret",
        Taint::Secret => "Secret",
        Taint::Random => "Random",
        Taint::TimeDependent => "TimeDependent",
        other => panic!("unmodeled taint {other:?}"),
    }
}

fn slot_value_name(value: Option<SlotValue>, taint: Taint) -> String {
    match value {
        Some(SlotValue::I64(value)) => format!("I64:{value}@{}", taint_name(taint)),
        None => format!("E@{}", taint_name(taint)),
        Some(other) => panic!("model only emits I64 slots, got {other:?}"),
    }
}

fn compare_seed(columns: &[&str], events: &[JournalEvent]) {
    let run = RunId::new(1);
    match recover_raw_runtime_frame_seed_from_events(events) {
        Ok(seed) => {
            assert_eq!(columns[3], "Ok");
            assert_eq!(columns[4], seed.step_count.to_string());
            assert_eq!(columns[5], seed.slot_count.to_string());
            assert_eq!(columns[6], seed.first_step.get().to_string());
            assert_eq!(columns[7], seed.pc.get().to_string());
            let states = (0..seed.step_count)
                .map(|step| {
                    seed.steps
                        .iter()
                        .find(|entry| entry.step == StepIdx::new(step))
                        .map_or("Pending", |entry| seed_state_name(entry.state))
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(columns[8], states);
            let slots = (0..seed.slot_count)
                .map(|slot| {
                    seed.slots
                        .iter()
                        .find(|entry| entry.slot == SlotIdx::new(slot))
                        .map_or_else(
                            || "E@Clean".to_owned(),
                            |entry| slot_value_name(Some(entry.value), entry.taint),
                        )
                })
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(columns[9], slots);
            assert_eq!(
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
            assert_eq!(columns[3], "CorruptSlotTaint");
            for index in 4..=10 {
                assert_eq!(columns[index], "-");
            }
        }
        Err(error) => panic!("unexpected seed replay result for {run:?}: {error:?}"),
    }
}

fn compare_summary(columns: &[&str], events: &[JournalEvent]) {
    let RecoveryHydration::Summary(summary) =
        summarize_recovery_events(events).expect("bounded journal summary replays")
    else {
        panic!("summary API returned an unexpected seed product");
    };
    assert_eq!(columns[11], summary.steps_started.to_string());
    assert_eq!(columns[12], summary.steps_succeeded.to_string());
    assert_eq!(columns[13], summary.actions_scheduled.to_string());
    assert_eq!(columns[14], summary.actions_resolved.to_string());
    assert_eq!(columns[15], summary.suspensions.to_string());
    assert_eq!(columns[16], summary.slots_written.to_string());
}

fn compare_raw_hydration(columns: &[&str], events: &[JournalEvent], run: RunId) {
    let error = hydrate_run_frame_from_events(events, run)
        .expect_err("frame-only event history lacks authoritative run state");
    match error {
        RecoveryError::UnsupportedFrameSeed { reason, .. } => {
            assert_eq!(columns[17], "Err");
            assert_eq!(columns[18], reason);
        }
        RecoveryError::CorruptSlotTaint { .. } => {
            assert_eq!(columns[17], "Err");
            assert_eq!(columns[18], "CorruptSlotTaint");
        }
        RecoveryError::ReplayDivergence { detail, .. }
            if detail == "derived step_count is zero" =>
        {
            assert_eq!(columns[17], "Err");
            assert_eq!(columns[18], "ReplayDivergence:zero_steps");
        }
        error => panic!("unexpected raw frame hydration result: {error:?}"),
    }
}

fn compare_tail_hydration(columns: &[&str], events: &[JournalEvent], run: RunId) {
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    };
    match hydrate_run_frame(&snapshot, events, run) {
        Ok(frame) => {
            assert_eq!(columns[19], "Ok");
            assert_eq!(columns[20], "-");
            assert_eq!(columns[21], "1");
            assert_eq!(columns[22], frame.step_count().to_string());
            assert_eq!(columns[23], frame.slot_count().to_string());
            assert_eq!(columns[24], frame.pc().get().to_string());
            assert_eq!(columns[25], frame.executed().to_string());
            assert_eq!(columns[26], frame.parallel_in_flight().to_string());
            assert_eq!(columns[27], frame.max_parallel_in_flight().to_string());
            assert_eq!(columns[28], frame.written_slot_count().to_string());
            let states = frame
                .states_snapshot()
                .into_iter()
                .map(frame_state_name)
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(columns[29], states);
            let values = frame.slots_snapshot();
            let taints = frame.taint_snapshot();
            let slots = values
                .into_iter()
                .zip(taints)
                .map(|(value, taint)| slot_value_name(value, taint))
                .collect::<Vec<_>>()
                .join(",");
            assert_eq!(columns[30], slots);
        }
        Err(error) => {
            assert_eq!(
                columns[19], "Err",
                "{} {}: {error:?}",
                columns[0], columns[1]
            );
            for index in 21..=30 {
                assert_eq!(columns[index], "-");
            }
            let expected = columns[20];
            match (expected, error) {
                ("pending_timers", RecoveryError::UnsupportedFrameSeed { reason, .. })
                | ("pending_asks", RecoveryError::UnsupportedFrameSeed { reason, .. })
                | ("pending_actions", RecoveryError::UnsupportedFrameSeed { reason, .. })
                | ("slot_values", RecoveryError::UnsupportedFrameSeed { reason, .. }) => {
                    assert_eq!(reason, expected)
                }
                ("slot_value", RecoveryError::ReplayDivergence { detail, .. }) => {
                    assert!(detail.contains("slot value decode failed"))
                }
                ("zero_steps", RecoveryError::ReplayDivergence { detail, .. }) => {
                    assert_eq!(detail, "derived step_count is zero")
                }
                ("CorruptSlotTaint", RecoveryError::CorruptSlotTaint { .. }) => {}
                ("parallel", RecoveryError::ReplayDivergence { detail, .. }) => {
                    assert_eq!(detail, "parallel_in_flight overflow")
                }
                (code, error) => {
                    panic!("tail model error {code} disagrees with shipping result {error:?}")
                }
            }
        }
    }
}

#[test]
fn frame_hydration_model_replays_tlc_seeds() {
    let fixture: Vec<_> = MODEL_ROWS.lines().filter(|line| !line.is_empty()).collect();
    assert!(!fixture.is_empty(), "TLC fixture is empty");
    assert!(
        fixture.windows(2).all(|pair| pair[0] < pair[1]),
        "fixture must be unique and LC_ALL=C sorted"
    );

    let mut case_prefixes: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    let mut event_codes = BTreeSet::new();
    for line in fixture {
        let columns: Vec<_> = line.split('|').collect();
        assert_eq!(columns.len(), 31, "malformed TLC transition row: {line}");
        let case = columns[0];
        let prefix = columns[1].parse::<usize>().expect("numeric prefix index");
        case_prefixes.entry(case).or_default().insert(prefix);
        for event in columns[2].split(',') {
            if !event.is_empty() && event != "-" {
                event_codes.insert(event.chars().next().expect("event code"));
            }
        }
        let run = RunId::new(1);
        let events = decode_journal(columns[2], run);
        assert_eq!(
            events.len(),
            prefix,
            "journal is not the emitted prefix for {case}"
        );
        compare_seed(&columns, &events);
        compare_summary(&columns, &events);
        compare_raw_hydration(&columns, &events, run);
        compare_tail_hydration(&columns, &events, run);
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
    assert_eq!(
        case_prefixes.keys().copied().collect::<BTreeSet<_>>(),
        expected_cases.into_iter().collect()
    );
    for (case, prefixes) in case_prefixes {
        assert_eq!(
            prefixes,
            (1..=expected_prefixes(case)).collect(),
            "incomplete prefix history for {case}"
        );
    }
    assert_eq!(
        event_codes,
        ['A', 'B', 'C', 'D', 'F', 'L', 'M', 'S', 'V', 'W', 'X', 'Y']
            .into_iter()
            .collect()
    );
}
