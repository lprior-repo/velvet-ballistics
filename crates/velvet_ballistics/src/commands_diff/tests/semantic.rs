//! VB-098: comparison concerns semantic event content, never formatted summaries.
use super::{compute_diff, diff_event_summary, event_name, events_differ};
use proptest::prelude::*;
use std::slice::from_ref;
use vb_storage::JournalEvent;

#[path = "catalog.rs"]
pub(crate) mod catalog;
#[path = "drift.rs"]
mod drift;
#[path = "fixtures.rs"]
mod fixtures;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn diff_event_summary_returns_retry_timer_scheduled() -> Check {
    let run = vb_core::RunId::new(1);
    let step = vb_core::StepIdx::new(2);
    let ticket = vb_core::ActionTicket {
        step,
        ..fixtures::ticket(run)
    };
    let event = JournalEvent::RetryTimerScheduled {
        run,
        seq: vb_storage::EventSeq::new(10),
        step,
        attempt: 1,
        timer: fixtures::timer(ticket, 8)?,
    };
    check_assert_eq!(
        diff_event_summary(&event),
        serde_json::json!({
            "type": "RetryTimerScheduled", "seq": 10, "step": 2,
            "attempt": 1, "timer": "[REDACTED]"
        })
    );
    Ok(())
}

#[test]
fn every_ordered_variant_pair_matches_only_its_own_kind() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    check_assert_eq!(rows.len(), 38);
    for (i, left) in rows.iter().enumerate() {
        check_assert_ne!(event_name(left), "Unknown");
        check_assert_eq!(
            diff_event_summary(left)
                .get("type")
                .ok_or("missing event type")?,
            event_name(left)
        );
        for (j, right) in rows.iter().enumerate() {
            let label = (event_name(left), event_name(right));
            check_assert_eq!(
                std::mem::discriminant(left) == std::mem::discriminant(right),
                i == j,
                "{label:?}"
            );
            check_assert_eq!(events_differ(left, right), i != j, "{label:?}");
            let result = compute_diff(from_ref(left), from_ref(right));
            check_assert_eq!(result.diffs.is_empty(), i == j, "{label:?}");
            if i != j {
                check_condition!(
                    result
                        .diffs
                        .iter()
                        .any(|d| d["kind"] == "changed" && d["index"] == 0),
                    "{label:?}"
                );
            }
        }
    }
    Ok(())
}

fn same_content(a: &[JournalEvent], b: &[JournalEvent]) -> Check {
    check_assert_eq!(a.len(), b.len());
    for (left, right) in a.iter().zip(b) {
        check_condition!(
            !events_differ(left, right),
            "{} changed with metadata",
            event_name(left)
        );
        check_condition!(
            !events_differ(right, left),
            "{} asymmetric",
            event_name(left)
        );
    }
    check_condition!(compute_diff(a, b).diffs.is_empty());
    Ok(())
}

#[test]
fn changing_only_run_sequence_or_wall_clock_does_not_change_any_event() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    same_content(&rows, &catalog::rows(2, 1, 100)?)?;
    same_content(&rows, &catalog::rows(1, 9, 100)?)?;
    same_content(&rows, &catalog::rows(1, 1, 999)?)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    #[test]
    fn metadata_equivalence_is_transitive(run in 2..u32::MAX, seq in 2..u32::MAX, clock in any::<u32>()) {
        let fail = |error: Box<dyn std::error::Error>| TestCaseError::fail(error.to_string());
        let a = catalog::rows(1,1,100).map_err(fail)?;
        let b = catalog::rows(run,seq,clock).map_err(fail)?;
        let c = catalog::rows(seq,run,clock / 2).map_err(fail)?;
        same_content(&a,&b).map_err(fail)?;
        same_content(&b,&c).map_err(fail)?;
        same_content(&a,&c).map_err(fail)?;
    }
}

#[test]
fn reports_do_not_expose_nested_payloads_or_gate_reasons() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    for event in &rows {
        let field = match event {
            JournalEvent::RetryTimerScheduled { .. } => "timer",
            JournalEvent::RunContinuation { .. } => "carrier",
            JournalEvent::GateDecisionEvent { .. }
            | JournalEvent::GateDecisionBoundEvent { .. } => "record",
            JournalEvent::GateOpenedEvent { .. } | JournalEvent::GateOpenedBoundEvent { .. } => {
                "gate"
            }
            _ => continue,
        };
        check_assert_eq!(
            diff_event_summary(event).get(field).ok_or(field)?,
            "[REDACTED]"
        );
    }
    for result in [compute_diff(&rows, &[]), compute_diff(&[], &rows)] {
        let report = serde_json::to_string(&result.diffs)?;
        check_condition!(!report.contains("sensitive-operator-reason"));
        check_condition!(!report.contains("217, 183, 199, 151"));
        check_condition!(!report.contains("217,183,199,151"));
        check_condition!(!report.contains("OwnedContinuationCarrier"));
    }
    Ok(())
}

#[test]
fn different_secrets_compare_unequal_even_when_rendered_identically() -> Check {
    use vb_core::{RunId, SlotIdx, SlotValue, Taint};
    use vb_storage::EventSeq;
    for extra in [Some(Taint::Secret), Some(Taint::DerivedFromSecret), None] {
        let envelope = match extra {
            Some(taint) => {
                vb_storage::encode_slot_written_extra(taint, None).map_err(|e| format!("{e:?}"))?
            }
            None => vec![255],
        };
        let slot = |n| -> Check<JournalEvent> {
            Ok(JournalEvent::SlotWrittenEvent {
                run: RunId::new(1),
                seq: EventSeq::ZERO,
                attempt: 1,
                slot: SlotIdx::ZERO,
                value: Some(postcard::to_allocvec(&SlotValue::I64(n))?),
                extra: Some(envelope.clone()),
            })
        };
        let a = [slot(763125)?];
        let b = [slot(983256)?];
        let changed = compute_diff(&a, &b);
        check_condition!(changed.diffs.iter().any(|d| d["kind"] == "changed"));
        for result in [changed, compute_diff(&a, &[]), compute_diff(&[], &b)] {
            let text = serde_json::to_string(&result.diffs)?;
            check_condition!(!text.contains("763125") && !text.contains("983256"));
        }
    }
    Ok(())
}
