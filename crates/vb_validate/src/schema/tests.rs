#[path = "event_trigger_tests.rs"]
mod event_trigger_tests;

#[path = "reserved_id_tests.rs"]
mod reserved_id_tests;

#[path = "primitive_vocabulary_tests.rs"]
mod primitive_vocabulary_tests;

#[test]
fn full_schema_header_matrix() {
    use super::{FieldValue, StepDoc, WorkflowDoc, validate_workflow_schema};
    const VERSION: &str = "velvet-ballistics/v1";
    for token in [VERSION, "", "velvet-ballistics/v2"] {
        for kind in ["manual", "webhook", "schedule", "event", "http", "unknown"] {
            let step = StepDoc::from_pairs(vec![
                ("id".to_owned(), FieldValue::String("s1".to_owned())),
                ("finish".to_owned(), FieldValue::Empty),
            ]);
            let doc = WorkflowDoc::from_pairs(vec![
                ("version".to_owned(), FieldValue::String(token.to_owned())),
                ("name".to_owned(), FieldValue::String("sample".to_owned())),
                (
                    "when".to_owned(),
                    FieldValue::Mapping(vec![(kind.to_owned(), FieldValue::Empty)]),
                ),
                ("steps".to_owned(), FieldValue::Sequence(vec![step])),
            ]);
            let result = validate_workflow_schema(&doc);
            assert_eq!(result, validate_workflow_schema(&doc));
            assert_eq!(
                result.is_ok(),
                token == VERSION && matches!(kind, "manual" | "webhook")
            );
        }
    }
}
