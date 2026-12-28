#![forbid(unsafe_code)]
#![allow(unexpected_cfgs)]

use std::collections::HashSet;

use proptest::prelude::*;
use vb_validate::ValidationError;
use vb_validate::schema::{
    FieldValue, StepDoc, WorkflowDoc, validate_single_primitive, validate_step_fields,
    validate_trigger, validate_version, validate_workflow_schema,
};

fn make_doc(fields: Vec<(&str, FieldValue)>) -> WorkflowDoc {
    WorkflowDoc::from_pairs(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn make_step(fields: Vec<(&str, FieldValue)>) -> StepDoc {
    StepDoc::from_pairs(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn proptest_validate_workflow_schema_idempotent(
        version_len in 0usize..128usize,
        trigger_len in 0usize..64usize,
        step_field_len in 0usize..64usize,
    ) {
        let version = "a".repeat(version_len);
        let trigger_kind = "b".repeat(trigger_len);
        let step_field = "c".repeat(step_field_len);

        let doc = make_doc(vec![
            ("version", FieldValue::String(version.clone())),
            ("name", FieldValue::String("test".to_owned())),
            (
                "when",
                FieldValue::Mapping(vec![(trigger_kind.clone(), FieldValue::Empty)]),
            ),
            (
                "steps",
                FieldValue::Sequence(vec![make_step(vec![
                    ("id", FieldValue::String("step1".to_owned())),
                    (step_field.as_str(), FieldValue::Empty),
                ])]),
            ),
        ]);

        let r1 = validate_workflow_schema(&doc);
        let r2 = validate_workflow_schema(&doc);
        let r3 = validate_workflow_schema(&doc);

        prop_assert_eq!(r1.clone(), r2.clone());
        prop_assert_eq!(r2, r3);
    }

    #[test]
    fn proptest_schema_roundtrip_preserves_field_names(
        n_fields in 0usize..16usize,
    ) {
        let mut seen = HashSet::new();
        let mut pairs: Vec<(String, FieldValue)> = Vec::new();
        let mut expected_fnames: Vec<String> = Vec::new();
        for i in 0..n_fields {
            let name = format!("field_{i}");
            if seen.insert(name.clone()) {
                pairs.push((name.clone(), FieldValue::Empty));
                expected_fnames.push(name.clone());
            }
        }
        if pairs.is_empty() {
            return Ok(());
        }

        let doc = WorkflowDoc::from_pairs(pairs);

        let actual_fnames: Vec<String> = doc
            .field_names()
            .into_iter()
            .map(|s| s.to_owned())
            .collect();

        prop_assert_eq!(actual_fnames, expected_fnames);
    }

    #[test]
    fn proptest_validate_version_accepts_canonical_version_only(
        _dummy in 0usize..1usize,
    ) {
        let doc = make_doc(vec![(
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        )]);
        prop_assert_eq!(validate_version(&doc), Ok(()));
    }

    #[test]
    fn proptest_validate_version_rejects_non_canonical(
        version_len in 0usize..64usize,
    ) {
        let version: String = "x".repeat(version_len);
        prop_assume!(version != "velvet-ballistics/v1");
        let doc = make_doc(vec![("version", FieldValue::String(version.clone()))]);
        let result = validate_version(&doc);
        prop_assert!(result.is_err());
    }

    #[test]
    fn proptest_validate_single_primitive_exactly_one_accepted(
        prim_idx in 0usize..11usize,
    ) {
        let prims = [
            "set", "do", "choose", "for_each", "together", "collect",
            "reduce", "repeat", "wait", "ask", "finish",
        ];
        let Some(&prim) = prims.get(prim_idx) else {
            prop_assert!(false, "prim_idx {prim_idx} out of bounds");
            return Ok(());
        };
        let step = make_step(vec![
            ("id", FieldValue::String("step1".to_owned())),
            (prim, FieldValue::Empty),
        ]);
        prop_assert_eq!(validate_single_primitive(&step), Ok(()));
    }

    #[test]
    fn proptest_validate_single_primitive_zero_primitives_rejected(
        extra_field_count in 0usize..6usize,
    ) {
        let mut step_fields: Vec<(&str, FieldValue)> = vec![
            ("id", FieldValue::String("step1".to_owned())),
        ];
        for _i in 0..extra_field_count {
            step_fields.push(("then", FieldValue::Empty));
        }
        let step = make_step(step_fields);
        let result = validate_single_primitive(&step);
        prop_assert_eq!(result, Err(ValidationError::MissingStepPrimitive));
    }

    #[test]
    fn proptest_validate_single_primitive_multiple_primitives_rejected(
        prim1_idx in 0usize..11usize,
        prim2_idx in 0usize..11usize,
    ) {
        let prims = [
            "set", "do", "choose", "for_each", "together", "collect",
            "reduce", "repeat", "wait", "ask", "finish",
        ];
        prop_assume!(prim1_idx != prim2_idx);
        let (Some(&prim1), Some(&prim2)) = (prims.get(prim1_idx), prims.get(prim2_idx)) else {
            prop_assert!(false, "prim indices out of bounds");
            return Ok(());
        };
        let step = make_step(vec![
            ("id", FieldValue::String("step1".to_owned())),
            (prim1, FieldValue::Empty),
            (prim2, FieldValue::Empty),
        ]);
        prop_assert_eq!(
            validate_single_primitive(&step),
            Err(ValidationError::MultipleStepPrimitives)
        );
    }

    #[test]
    fn proptest_workflow_doc_get_string_roundtrip(str_len in 0usize..128usize) {
        let value = "y".repeat(str_len);
        let doc = make_doc(vec![("name", FieldValue::String(value.clone()))]);
        prop_assert_eq!(doc.get_string("name"), Some(value.as_str()));
    }

    #[test]
    fn proptest_workflow_doc_has_field_consistency(
        n_fields in 1usize..8usize,
    ) {
        let mut pairs: Vec<(String, FieldValue)> = Vec::new();
        let mut all_names: Vec<String> = Vec::new();
        for i in 0..n_fields {
            let name = format!("field_{i}");
            pairs.push((name.clone(), FieldValue::Empty));
            all_names.push(name.clone());
        }
        let doc = WorkflowDoc::from_pairs(pairs);

        for name in &all_names {
            prop_assert!(doc.has_field(name));
        }
        prop_assert!(!doc.has_field("nonexistent_field_xyz"));
    }

    #[test]
    fn proptest_step_doc_field_names_matches(n_fields in 0usize..10usize) {
        let mut step_fields: Vec<(&str, FieldValue)> = Vec::new();
        for _i in 0..n_fields {
            step_fields.push(("id", FieldValue::Empty));
        }
        let step = make_step(step_fields);
        prop_assert_eq!(step.field_names().len(), n_fields);
    }

    #[test]
    fn proptest_all_validators_deterministic(
        version_len in 0usize..64usize,
        trigger_len in 0usize..64usize,
    ) {
        let version = "a".repeat(version_len);
        let trigger_kind = "b".repeat(trigger_len);

        let doc_v = make_doc(vec![("version", FieldValue::String(version.clone()))]);
        let r1 = validate_version(&doc_v);
        let r2 = validate_version(&doc_v);
        prop_assert_eq!(r1, r2);

        let doc_t = make_doc(vec![(
            "when",
            FieldValue::Mapping(vec![(trigger_kind.clone(), FieldValue::Empty)]),
        )]);
        let r1t = validate_trigger(&doc_t);
        let r2t = validate_trigger(&doc_t);
        prop_assert_eq!(r1t, r2t);
    }

    #[test]
    fn proptest_field_value_sequence_roundtrip(n_steps in 0usize..8usize) {
        let mut steps = Vec::new();
        for i in 0..n_steps {
            steps.push(make_step(vec![
                ("id", FieldValue::String(format!("step{i}"))),
                ("finish", FieldValue::Empty),
            ]));
        }
        let doc = make_doc(vec![("steps", FieldValue::Sequence(steps))]);
        let seq = doc.get_sequence("steps");
        if let Some(s) = seq {
            prop_assert_eq!(s.len(), n_steps);
        } else {
            prop_assert_eq!(n_steps, 0);
        }
    }

    #[test]
    fn proptest_validate_step_fields_accepts_valid_shape(
        prim_idx in 0usize..11usize,
    ) {
        let prims = [
            "set", "do", "choose", "for_each", "together", "collect",
            "reduce", "repeat", "wait", "ask", "finish",
        ];
        let Some(&prim) = prims.get(prim_idx) else {
            prop_assert!(false, "prim_idx {prim_idx} out of bounds");
            return Ok(());
        };
        let doc = make_doc(vec![(
            "steps",
            FieldValue::Sequence(vec![make_step(vec![
                ("id", FieldValue::String("s1".to_owned())),
                (prim, FieldValue::Empty),
            ])]),
        )]);
        prop_assert_eq!(validate_step_fields(&doc), Ok(()));
    }

    #[test]
    fn proptest_validate_step_fields_rejects_unknown(
        unknown_name_len in 4usize..32usize,
    ) {
        let unknown_field = "x".repeat(unknown_name_len);
        let doc = make_doc(vec![(
            "steps",
            FieldValue::Sequence(vec![make_step(vec![
                ("id", FieldValue::String("s1".to_owned())),
                ("finish", FieldValue::Empty),
                (unknown_field.as_str(), FieldValue::Empty),
            ])]),
        )]);
        prop_assert_eq!(
            validate_step_fields(&doc),
            Err(ValidationError::UnknownStepField)
        );
    }

    #[test]
    fn proptest_validate_trigger_rejects_empty_when_mapping(
        _dummy in 0usize..1usize,
    ) {
        let doc = make_doc(vec![("when", FieldValue::Mapping(vec![]))]);
        let result = validate_trigger(&doc);
        prop_assert_eq!(
            result,
            Err(ValidationError::MissingRequiredField {
                field: "when".to_owned(),
            })
        );
    }
}

#[test]
fn kani_integration_valid_workflow_passes_all_schema_gates() {
    let doc = make_doc(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("test".to_owned())),
        (
            "when",
            FieldValue::Mapping(vec![("manual".to_owned(), FieldValue::Empty)]),
        ),
        (
            "steps",
            FieldValue::Sequence(vec![make_step(vec![
                ("id", FieldValue::String("step1".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    assert_eq!(validate_workflow_schema(&doc), Ok(()));
}

#[test]
fn kani_integration_version_mismatch_is_invalid_version() {
    let doc = make_doc(vec![("version", FieldValue::String("v2.0".to_owned()))]);
    assert_eq!(
        validate_version(&doc),
        Err(ValidationError::InvalidVersion {
            version: "v2.0".to_owned(),
        })
    );
}

#[test]
fn kani_integration_http_trigger_is_rejected() {
    let doc = make_doc(vec![(
        "when",
        FieldValue::Mapping(vec![("http".to_owned(), FieldValue::Empty)]),
    )]);
    assert_eq!(
        validate_trigger(&doc),
        Err(ValidationError::HttpTriggerOutOfCore)
    );
}

#[test]
fn kani_integration_empty_workflow_is_rejected() {
    let doc = make_doc(vec![]);
    assert!(validate_workflow_schema(&doc).is_err());
}

#[test]
fn kani_integration_duplicate_field_caught() {
    let doc = make_doc(vec![
        ("name", FieldValue::String("first".to_owned())),
        ("name", FieldValue::String("second".to_owned())),
    ]);
    assert_eq!(
        validate_workflow_schema(&doc),
        Err(ValidationError::DuplicateKey)
    );
}

#[test]
fn kani_integration_multiple_primitives_caught() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("set", FieldValue::Empty),
        ("do", FieldValue::Empty),
        ("finish", FieldValue::Empty),
    ]);
    assert_eq!(
        validate_single_primitive(&step),
        Err(ValidationError::MultipleStepPrimitives)
    );
}

#[test]
fn kani_integration_missing_primitive_caught() {
    let step = make_step(vec![("id", FieldValue::String("bare_step".to_owned()))]);
    assert_eq!(
        validate_single_primitive(&step),
        Err(ValidationError::MissingStepPrimitive)
    );
}

#[test]
fn kani_integration_get_string_returns_correct_value() {
    let doc = make_doc(vec![("name", FieldValue::String("my_workflow".to_owned()))]);
    assert_eq!(doc.get_string("name"), Some("my_workflow"));
}

#[test]
fn kani_integration_has_field_positive_and_negative() {
    let doc = make_doc(vec![(
        "version",
        FieldValue::String("velvet-ballistics/v1".to_owned()),
    )]);
    assert!(doc.has_field("version"));
    assert!(!doc.has_field("name"));
}

#[test]
fn kani_integration_manual_trigger_accepted() {
    let doc = make_doc(vec![(
        "when",
        FieldValue::Mapping(vec![("manual".to_owned(), FieldValue::Empty)]),
    )]);
    assert_eq!(validate_trigger(&doc), Ok(()));
}

#[test]
fn kani_integration_schedule_trigger_with_cron_accepted() {
    let doc = make_doc(vec![(
        "when",
        FieldValue::Mapping(vec![(
            "schedule".to_owned(),
            FieldValue::Mapping(vec![(
                "cron".to_owned(),
                FieldValue::String("0 0 * * *".to_owned()),
            )]),
        )]),
    )]);
    assert_eq!(validate_trigger(&doc), Ok(()));
}

#[test]
fn kani_integration_event_trigger_with_type_accepted() {
    let doc = make_doc(vec![(
        "when",
        FieldValue::Mapping(vec![(
            "event".to_owned(),
            FieldValue::Mapping(vec![(
                "type".to_owned(),
                FieldValue::String("job.created".to_owned()),
            )]),
        )]),
    )]);
    assert_eq!(validate_trigger(&doc), Ok(()));
}

#[test]
fn kani_integration_webhook_trigger_accepted() {
    let doc = make_doc(vec![(
        "when",
        FieldValue::Mapping(vec![("webhook".to_owned(), FieldValue::Mapping(vec![]))]),
    )]);
    assert_eq!(validate_trigger(&doc), Ok(()));
}

#[test]
fn kani_integration_step_with_set_primitive_accepted() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("set", FieldValue::Empty),
    ]);
    assert_eq!(validate_single_primitive(&step), Ok(()));
}

#[test]
fn kani_integration_step_with_repeat_primitive_accepted() {
    let step = make_step(vec![
        ("id", FieldValue::String("repeat_step".to_owned())),
        ("repeat", FieldValue::Empty),
    ]);
    assert_eq!(validate_single_primitive(&step), Ok(()));
}

#[test]
fn kani_integration_step_with_collect_primitive_accepted() {
    let step = make_step(vec![
        ("id", FieldValue::String("collect_step".to_owned())),
        ("collect", FieldValue::Empty),
    ]);
    assert_eq!(validate_single_primitive(&step), Ok(()));
}

#[test]
fn kani_integration_unknown_top_level_field_is_caught() {
    let doc = make_doc(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("test".to_owned())),
        (
            "when",
            FieldValue::Mapping(vec![("manual".to_owned(), FieldValue::Empty)]),
        ),
        (
            "steps",
            FieldValue::Sequence(vec![make_step(vec![
                ("id", FieldValue::String("s1".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
        ("bogus_top_level", FieldValue::Empty),
    ]);
    assert_eq!(
        validate_workflow_schema(&doc),
        Err(ValidationError::UnknownTopLevelField)
    );
}

#[test]
fn kani_integration_step_with_reduce_primitive_accepted() {
    let step = make_step(vec![
        ("id", FieldValue::String("reduce_step".to_owned())),
        ("reduce", FieldValue::Empty),
    ]);
    assert_eq!(validate_single_primitive(&step), Ok(()));
}

#[test]
fn kani_integration_multiple_triggers_rejected() {
    let doc = make_doc(vec![(
        "when",
        FieldValue::Mapping(vec![
            ("manual".to_owned(), FieldValue::Empty),
            ("schedule".to_owned(), FieldValue::Mapping(vec![])),
        ]),
    )]);
    assert_eq!(
        validate_trigger(&doc),
        Err(ValidationError::UnsupportedTrigger {
            trigger: "multiple triggers".to_owned(),
        })
    );
}
