#![forbid(unsafe_code)]

use crate::ValidationError;
use crate::schema::{
    FieldValue, StepDoc, WorkflowDoc, validate_single_primitive, validate_trigger,
    validate_version, validate_workflow_schema,
};

const VERSION: &str = "velvet-ballistics/v1";

// The validators dispatch on exact names. Include each accepted token and
// witnesses for missing, wrong-type and unknown inputs. Only one mapping
// level is needed to reach the trigger branches checked here.
fn version() -> &'static str {
    match kani::any::<u8>() {
        0 => VERSION,
        1 => "",
        _ => "velvet-ballistics/v2",
    }
}

fn trigger() -> &'static str {
    match kani::any::<u8>() {
        0 => "manual",
        1 => "webhook",
        2 => "schedule",
        3 => "event",
        4 => "http",
        _ => "unknown",
    }
}

fn field() -> &'static str {
    match kani::any::<u8>() {
        0 => "set",
        1 => "do",
        2 => "choose",
        3 => "for_each",
        4 => "together",
        5 => "collect",
        6 => "reduce",
        7 => "repeat",
        8 => "wait",
        9 => "ask",
        10 => "finish",
        _ => "other",
    }
}

fn single(key: &str, value: FieldValue) -> WorkflowDoc {
    WorkflowDoc::from_pairs(vec![(key.to_owned(), value)])
}

#[kani::proof]
// The canonical and unsupported version tokens both occupy 20 bytes.
// Include the final memcmp loop check.
#[kani::unwind(21)]
fn validate_version_deterministic() {
    let token = version();
    let doc = single("version", FieldValue::String(token.to_owned()));
    let result = validate_version(&doc);
    assert_eq!(result, validate_version(&doc));
    assert_eq!(result.is_ok(), token == VERSION);
    std::mem::forget(doc);
}

#[kani::proof]
// The longest trigger and error payload is "schedule" (8 bytes).
// Include the final memcmp loop check.
#[kani::unwind(9)]
fn validate_trigger_deterministic() {
    let kind = trigger();
    let doc = single(
        "when",
        FieldValue::Mapping(vec![(kind.to_owned(), FieldValue::Empty)]),
    );
    let result = validate_trigger(&doc);
    assert_eq!(result, validate_trigger(&doc));
    assert_eq!(result.is_ok(), matches!(kind, "manual" | "webhook"));
    std::mem::forget(doc);
}

#[kani::proof]
// STEP_PRIMITIVES contains 11 names. Include the final unsuccessful check.
#[kani::unwind(12)]
fn validate_single_primitive_deterministic() {
    let name = field();
    let step = StepDoc::from_pairs(vec![
        ("id".to_owned(), FieldValue::String("s1".to_owned())),
        (name.to_owned(), FieldValue::Empty),
    ]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, validate_single_primitive(&step));
    assert_eq!(result.is_ok(), name != "other");
    std::mem::forget(step);
}

#[kani::proof]
// The longest version token compared by memcmp occupies 20 bytes.
// Include the final memcmp loop check.
#[kani::unwind(21)]
fn validate_version_no_panic() {
    let token = version();
    let doc = single("version", FieldValue::String(token.to_owned()));
    let result = validate_version(&doc);
    if token == VERSION {
        assert!(result.is_ok());
    } else {
        assert!(
            matches!(result, Err(ValidationError::InvalidVersion { version }) if version == token)
        );
    }
    std::mem::forget(doc);
}

#[kani::proof]
// Trigger dispatch compares at most 8 bytes before rejecting a scalar body.
// Include the final memcmp loop check.
#[kani::unwind(9)]
fn validate_trigger_no_panic() {
    let kind = trigger();
    let body = FieldValue::String(version().to_owned());
    let doc = single("when", FieldValue::Mapping(vec![(kind.to_owned(), body)]));
    let result = validate_trigger(&doc);
    if kind == "http" {
        assert_eq!(result, Err(ValidationError::HttpTriggerOutOfCore));
    } else {
        assert!(matches!(
            result,
            Err(ValidationError::UnsupportedTrigger { .. })
        ));
    }
    std::mem::forget(doc);
}

#[kani::proof]
// Five fields, 11 primitive names and one terminating iterator check.
#[kani::unwind(12)]
fn validate_single_primitive_no_panic() {
    let fields = [field(), field(), field(), field()];
    let mut pairs = vec![("id".to_owned(), FieldValue::String("s1".to_owned()))];
    let mut count = 0;
    for name in fields {
        pairs.push((name.to_owned(), FieldValue::Empty));
        if name != "other" {
            count += 1;
        }
    }
    let step = StepDoc::from_pairs(pairs);
    let expected = match count {
        0 => Err(ValidationError::MissingStepPrimitive),
        1 => Ok(()),
        _ => Err(ValidationError::MultipleStepPrimitives),
    };
    assert_eq!(validate_single_primitive(&step), expected);
    std::mem::forget(step);
}

#[kani::proof]
// The longest scan is RESERVED_IDS (31 tokens and its termination check).
#[kani::unwind(32)]
fn validate_workflow_schema_deterministic() {
    let token = version();
    let kind = trigger();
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
    std::mem::forget(doc);
}

#[kani::proof]
// The longest field is "version" (7 bytes), plus the memcmp exit.
#[kani::unwind(8)]
fn workflow_doc_from_pairs_preserves_count() {
    let doc = WorkflowDoc::from_pairs(vec![
        ("version".to_owned(), FieldValue::String(VERSION.to_owned())),
        ("name".to_owned(), FieldValue::String(version().to_owned())),
    ]);
    assert_eq!(doc.field_names().as_slice(), &["version", "name"]);
    std::mem::forget(doc);
}

#[kani::proof]
// The longest symbolic field names, "for_each" and "together", occupy 8 bytes.
// Include the final memcmp loop check.
#[kani::unwind(9)]
fn step_doc_field_names_matches_input() {
    let name = field();
    let step = StepDoc::from_pairs(vec![
        ("id".to_owned(), FieldValue::String("step1".to_owned())),
        (name.to_owned(), FieldValue::Empty),
    ]);
    assert_eq!(step.field_names().as_slice(), &["id", name]);
    std::mem::forget(step);
}

#[kani::proof]
fn validate_version_handles_empty_doc() {
    let doc = WorkflowDoc::from_pairs(vec![]);
    assert!(
        matches!(validate_version(&doc), Err(ValidationError::MissingRequiredField { field }) if field == "version")
    );
    std::mem::forget(doc);
}

#[kani::proof]
// Only "name" has equal byte lengths on both sides of the comparison.
// "missing" fails the length check. Include the memcmp exit after 4 bytes.
#[kani::unwind(5)]
fn workflow_doc_has_field_consistent() {
    let doc = single("name", FieldValue::String(version().to_owned()));
    assert!(doc.has_field("name"));
    assert!(!doc.has_field("missing"));
    std::mem::forget(doc);
}

#[kani::proof]
// The header is the only varying part of the valid single-finish document.
// The 20-byte version and all trigger names fit the existing comparison bound.
#[kani::unwind(32)]
fn header_decision_is_deterministic() {
    let token = version();
    let kind = trigger();
    let mapping = [(kind.to_owned(), FieldValue::Empty)];
    let validate = || crate::schema::validate_header(Some(token), Some(&mapping));
    let result = validate();
    assert_eq!(result, validate());
    assert_eq!(
        result.is_ok(),
        token == VERSION && matches!(kind, "manual" | "webhook")
    );
    std::mem::forget(mapping);
}
