//! VB-123: test both CLI projections against the same typed rows as the diff.
use crate::commands_diff::event_name;
use crate::commands_diff::tests::semantic::catalog;
type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
use crate::{events::event_line, replay::event_to_json};
use vb_storage::JournalEvent;

#[test]
fn every_row_has_a_stable_label_and_actual_sequence_on_both_surfaces() -> Check {
    for row in catalog::rows(73, 47, 987654321)? {
        let label = match &row {
            JournalEvent::CompatibilityDecisionEvent { .. } => "CompatibilityDecisionEvent",
            JournalEvent::RunBudgetOriginEvent { .. } => "RunBudgetOriginEvent",
            _ => event_name(&row),
        };
        let line = event_line(&row);
        let value = event_to_json(&row);
        check_assert_ne!(label, "Unknown");
        check_assert_eq!(
            value.get("seq").and_then(serde_json::Value::as_u64),
            Some(row.seq().get()),
            "{label}"
        );
        check_assert_eq!(
            value.get("type").and_then(serde_json::Value::as_str),
            Some(label)
        );
        check_condition!(line.starts_with("  seq=47"), "{line}");
        check_condition!(line.split_whitespace().nth(1) == Some(label), "{line}");
    }
    Ok(())
}

#[test]
fn event_output_excludes_payloads_credentials_and_operator_input() -> Check {
    for mut row in catalog::rows(73, 47, 987654321)? {
        if let JournalEvent::RunAnswered { answer, .. } = &mut row {
            *answer = vb_core::ConstValue::I64(971238719);
        }
        let rendered = format!("{} {}", event_line(&row), event_to_json(&row));
        for private in [
            "971238719",
            "sensitive-operator-reason",
            "217, 183, 199, 151",
            "217,183,199,151",
            "OwnedContinuationCarrier",
            "idempotency_key",
            "fencing_token",
            "ApproverId",
            "GateOutcomeRecord",
        ] {
            check_condition!(
                !rendered.contains(private),
                "{} exposed {private}",
                event_name(&row)
            );
        }
    }
    Ok(())
}
