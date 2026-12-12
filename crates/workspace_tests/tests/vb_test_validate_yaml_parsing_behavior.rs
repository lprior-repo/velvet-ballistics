#![forbid(unsafe_code)]

use vb_core::action::ActionContract;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNode, CompiledNodeKind, ResourceContract, WorkflowParts};
use vb_validate::ValidationError;
use vb_validate::schema::{
    FieldValue, StepDoc, WorkflowDoc, validate_ids, validate_single_primitive,
    validate_step_fields, validate_trigger, validate_version, validate_workflow_schema,
};
use vb_validate::shared::{ValidationPipeline, validate, validate_with_contracts};

#[path = "common/mod.rs"]
mod common;

use common::workflow_fixture::finish_node;
fn make_workflow(fields: Vec<(&str, FieldValue)>) -> WorkflowDoc {
    WorkflowDoc::from_pairs(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn make_step(fields: Vec<(&str, FieldValue)>) -> StepDoc {
    StepDoc::from_pairs(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn make_parts(nodes: Vec<CompiledNode>, slot_count: u16) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }
}

fn valid_workflow_doc() -> WorkflowDoc {
    make_workflow(vec![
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
    ])
}

#[test]
fn validate_workflow_schema_detects_duplicate_top_level_key() {
    let doc = make_workflow(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("first".to_owned())),
        ("name", FieldValue::String("second".to_owned())),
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
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Err(ValidationError::DuplicateKey));
}

#[test]
fn validate_workflow_schema_detects_duplicate_step_field_key() {
    let doc = make_workflow(vec![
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
                ("set", FieldValue::Empty),
                ("set", FieldValue::String("duplicate".to_owned())),
            ])]),
        ),
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Err(ValidationError::DuplicateKey));
}

#[test]
fn validate_workflow_schema_detects_missing_version() {
    let doc = make_workflow(vec![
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
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "version".to_owned(),
        })
    );
}

#[test]
fn validate_workflow_schema_detects_missing_name() {
    let doc = make_workflow(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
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
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "name".to_owned(),
        })
    );
}

#[test]
fn validate_workflow_schema_detects_missing_when() {
    let doc = make_workflow(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("test".to_owned())),
        (
            "steps",
            FieldValue::Sequence(vec![make_step(vec![
                ("id", FieldValue::String("s1".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "when".to_owned(),
        })
    );
}

#[test]
fn validate_workflow_schema_detects_missing_steps() {
    let doc = make_workflow(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("test".to_owned())),
        (
            "when",
            FieldValue::Mapping(vec![("manual".to_owned(), FieldValue::Empty)]),
        ),
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "steps".to_owned(),
        })
    );
}

#[test]
fn validate_workflow_schema_detects_unknown_top_level_field() {
    let doc = make_workflow(vec![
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
        ("unknown_toplevel", FieldValue::Empty),
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Err(ValidationError::UnknownTopLevelField));
}

#[test]
fn validate_workflow_schema_rejects_bogus_field() {
    let doc = make_workflow(vec![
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
        ("bogus_field", FieldValue::Empty),
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Err(ValidationError::UnknownTopLevelField));
}

#[test]
fn validate_step_fields_detects_unknown_step_field() {
    let doc = make_workflow(vec![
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
                ("nonsense", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_step_fields(&doc);
    assert_eq!(result, Err(ValidationError::UnknownStepField));
}

#[test]
fn validate_step_fields_rejects_legacy_save_field() {
    let doc = make_workflow(vec![(
        "steps",
        FieldValue::Sequence(vec![make_step(vec![
            ("id", FieldValue::String("s1".to_owned())),
            ("save", FieldValue::Empty),
        ])]),
    )]);
    let result = validate_step_fields(&doc);
    assert_eq!(result, Err(ValidationError::UnknownStepField));
}

#[test]
fn validate_version_accepts_canonical_version() {
    let doc = make_workflow(vec![(
        "version",
        FieldValue::String("velvet-ballistics/v1".to_owned()),
    )]);
    let result = validate_version(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_version_rejects_missing_version() {
    let doc = make_workflow(vec![("name", FieldValue::String("test".to_owned()))]);
    let result = validate_version(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "version".to_owned(),
        })
    );
}

#[test]
fn validate_version_rejects_wrong_version() {
    let doc = make_workflow(vec![(
        "version",
        FieldValue::String("not-velvet/v1".to_owned()),
    )]);
    let result = validate_version(&doc);
    assert_eq!(
        result,
        Err(ValidationError::InvalidVersion {
            version: "not-velvet/v1".to_owned(),
        })
    );
}

#[test]
fn validate_version_rejects_empty_version_string() {
    let doc = make_workflow(vec![("version", FieldValue::String(String::new()))]);
    let result = validate_version(&doc);
    assert_eq!(
        result,
        Err(ValidationError::InvalidVersion {
            version: String::new(),
        })
    );
}

#[test]
fn validate_version_rejects_future_version() {
    let doc = make_workflow(vec![(
        "version",
        FieldValue::String("velvet-ballistics/v99".to_owned()),
    )]);
    let result = validate_version(&doc);
    assert_eq!(
        result,
        Err(ValidationError::InvalidVersion {
            version: "velvet-ballistics/v99".to_owned(),
        })
    );
}

#[test]
fn validate_ids_accepts_valid_step_ids() {
    let doc = make_workflow(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("valid_ids".to_owned())),
        (
            "when",
            FieldValue::Mapping(vec![("manual".to_owned(), FieldValue::Empty)]),
        ),
        (
            "steps",
            FieldValue::Sequence(vec![
                make_step(vec![
                    ("id", FieldValue::String("step_one".to_owned())),
                    ("finish", FieldValue::Empty),
                ]),
                make_step(vec![
                    ("id", FieldValue::String("step_two".to_owned())),
                    ("finish", FieldValue::Empty),
                ]),
            ]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_ids_rejects_step_id_starting_with_digit() {
    let doc = make_workflow(vec![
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
                ("id", FieldValue::String("1bad".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(
        result,
        Err(ValidationError::InvalidId {
            id: "1bad".to_owned(),
        })
    );
}

#[test]
fn validate_ids_rejects_step_id_with_dash() {
    let doc = make_workflow(vec![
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
                ("id", FieldValue::String("bad-id".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(
        result,
        Err(ValidationError::InvalidId {
            id: "bad-id".to_owned(),
        })
    );
}

#[test]
fn validate_ids_rejects_reserved_id_runtime() {
    let doc = make_workflow(vec![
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
                ("id", FieldValue::String("runtime".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(
        result,
        Err(ValidationError::ReservedId {
            id: "runtime".to_owned(),
        })
    );
}

#[test]
fn validate_ids_rejects_reserved_id_now() {
    let doc = make_workflow(vec![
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
                ("id", FieldValue::String("now".to_owned())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(
        result,
        Err(ValidationError::ReservedId {
            id: "now".to_owned(),
        })
    );
}

#[test]
fn validate_ids_rejects_duplicate_step_id() {
    let doc = make_workflow(vec![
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
            FieldValue::Sequence(vec![
                make_step(vec![
                    ("id", FieldValue::String("step1".to_owned())),
                    ("finish", FieldValue::Empty),
                ]),
                make_step(vec![
                    ("id", FieldValue::String("step1".to_owned())),
                    ("finish", FieldValue::Empty),
                ]),
            ]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(
        result,
        Err(ValidationError::DuplicateId {
            id: "step1".to_owned(),
        })
    );
}

#[test]
fn validate_ids_rejects_too_long_id() {
    let long_id = "a".repeat(65);
    let doc = make_workflow(vec![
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
                ("id", FieldValue::String(long_id.clone())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(result, Err(ValidationError::InvalidId { id: long_id }));
}

#[test]
fn validate_ids_accepts_max_length_id() {
    let max_id = "a".repeat(64);
    let doc = make_workflow(vec![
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
                ("id", FieldValue::String(max_id.clone())),
                ("finish", FieldValue::Empty),
            ])]),
        ),
    ]);
    let result = validate_ids(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_trigger_accepts_manual_trigger() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![("manual".to_owned(), FieldValue::Empty)]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_trigger_accepts_webhook_trigger() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![("webhook".to_owned(), FieldValue::Mapping(vec![]))]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_trigger_accepts_schedule_trigger_with_cron() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![(
            "schedule".to_owned(),
            FieldValue::Mapping(vec![(
                "cron".to_owned(),
                FieldValue::String("0 0 * * *".to_owned()),
            )]),
        )]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_trigger_accepts_event_trigger_with_type() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![(
            "event".to_owned(),
            FieldValue::Mapping(vec![(
                "type".to_owned(),
                FieldValue::String("job.created".to_owned()),
            )]),
        )]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_trigger_rejects_http_trigger() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![("http".to_owned(), FieldValue::Empty)]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(result, Err(ValidationError::HttpTriggerOutOfCore));
}

#[test]
fn validate_trigger_rejects_empty_when_mapping() {
    let doc = make_workflow(vec![("when", FieldValue::Mapping(vec![]))]);
    let result = validate_trigger(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "when".to_owned(),
        })
    );
}

#[test]
fn validate_trigger_rejects_unsupported_trigger() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![("cron".to_owned(), FieldValue::Empty)]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(
        result,
        Err(ValidationError::UnsupportedTrigger {
            trigger: "cron".to_owned(),
        })
    );
}

#[test]
fn validate_trigger_rejects_event_without_name() {
    let doc = make_workflow(vec![(
        "when",
        FieldValue::Mapping(vec![("event".to_owned(), FieldValue::Mapping(vec![]))]),
    )]);
    let result = validate_trigger(&doc);
    assert_eq!(
        result,
        Err(ValidationError::UnsupportedTrigger {
            trigger: "event".to_owned(),
        })
    );
}

#[test]
fn validate_single_primitive_accepts_finish_step() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("finish", FieldValue::Empty),
    ]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_single_primitive_accepts_set_step() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("set", FieldValue::Empty),
    ]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_single_primitive_accepts_do_step() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("do", FieldValue::Empty),
    ]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_single_primitive_rejects_no_primitive() {
    let step = make_step(vec![("id", FieldValue::String("s1".to_owned()))]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, Err(ValidationError::MissingStepPrimitive));
}

#[test]
fn validate_single_primitive_rejects_multiple_primitives() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("set", FieldValue::Empty),
        ("finish", FieldValue::Empty),
    ]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, Err(ValidationError::MultipleStepPrimitives));
}

#[test]
fn validate_single_primitive_accepts_metadata_fields_with_primitive() {
    let step = make_step(vec![
        ("id", FieldValue::String("s1".to_owned())),
        ("name", FieldValue::String("Step One".to_owned())),
        ("if", FieldValue::String("$input.enabled".to_owned())),
        ("with", FieldValue::Mapping(vec![])),
        ("try_again", FieldValue::Mapping(vec![])),
        ("on_error", FieldValue::String("fail".to_owned())),
        ("then", FieldValue::String("done".to_owned())),
        ("set", FieldValue::Empty),
    ]);
    let result = validate_single_primitive(&step);
    assert_eq!(result, Ok(()));
}

#[test]
fn validation_pipeline_default_has_all_gates_enabled() {
    let pipeline = ValidationPipeline::default();
    assert!(pipeline.gate_07_expression_stack);
    assert!(pipeline.gate_08_accessor_paths);
    assert!(pipeline.gate_09_slot_references);
    assert!(pipeline.gate_10_node_kind_specific);
    assert!(pipeline.gate_11_loop_body_graph);
    assert!(pipeline.gate_12_action_contracts);
    assert!(pipeline.gate_13_no_slot_cycles);
    assert!(pipeline.gate_14_slot_type_consistency);
    assert!(pipeline.gate_15_determinism_proof);
}

#[test]
fn validation_pipeline_all_gates_creates_all_enabled() {
    let pipeline = ValidationPipeline::all_gates();
    assert!(pipeline.gate_07_expression_stack);
    assert!(pipeline.gate_08_accessor_paths);
    assert!(pipeline.gate_09_slot_references);
    assert!(pipeline.gate_10_node_kind_specific);
    assert!(pipeline.gate_11_loop_body_graph);
    assert!(pipeline.gate_12_action_contracts);
    assert!(pipeline.gate_13_no_slot_cycles);
    assert!(pipeline.gate_14_slot_type_consistency);
    assert!(pipeline.gate_15_determinism_proof);
}

#[test]
fn validation_pipeline_no_gates_creates_all_disabled() {
    let pipeline = ValidationPipeline::no_gates();
    assert!(!pipeline.gate_07_expression_stack);
    assert!(!pipeline.gate_08_accessor_paths);
    assert!(!pipeline.gate_09_slot_references);
    assert!(!pipeline.gate_10_node_kind_specific);
    assert!(!pipeline.gate_11_loop_body_graph);
    assert!(!pipeline.gate_12_action_contracts);
    assert!(!pipeline.gate_13_no_slot_cycles);
    assert!(!pipeline.gate_14_slot_type_consistency);
    assert!(!pipeline.gate_15_determinism_proof);
}

#[test]
fn validation_pipeline_validate_accepts_valid_parts() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.input_slots = Box::new([vb_core::workflow::CompiledInputSlot {
        slot: vb_core::SlotIdx::new(0),
        kind: vb_core::workflow::InputSlotKind::Any,
        constraint: vb_core::workflow::CompiledInputConstraint::required(),
    }]);
    let result = validate(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validation_pipeline_validate_rejects_out_of_range_slot_reference() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    let result = validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn validation_pipeline_short_circuits_on_first_error() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    let result = ValidationPipeline::default().validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn validation_pipeline_selective_gates_skip_disabled() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    let pipeline = ValidationPipeline {
        gate_09_slot_references: false,
        ..ValidationPipeline::no_gates()
    };
    let result = pipeline.validate(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validation_pipeline_validate_with_contracts_accepts_valid_parts() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.input_slots = Box::new([vb_core::workflow::CompiledInputSlot {
        slot: vb_core::SlotIdx::new(0),
        kind: vb_core::workflow::InputSlotKind::Any,
        constraint: vb_core::workflow::CompiledInputConstraint::required(),
    }]);
    let contracts: Vec<ActionContract> = vec![];
    let result = validate_with_contracts(&parts, &contracts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_workflow_schema_accepts_valid_minimal_workflow() {
    let doc = valid_workflow_doc();
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_workflow_schema_rejects_empty_workflow() {
    let doc = make_workflow(vec![]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(
        result,
        Err(ValidationError::MissingRequiredField {
            field: "version".to_owned(),
        })
    );
}

#[test]
fn validate_workflow_schema_composes_all_validators() {
    let doc = valid_workflow_doc();
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_workflow_schema_fails_on_first_error_in_sequence() {
    let doc = make_workflow(vec![
        (
            "version",
            FieldValue::String("velvet-ballistics/v1".to_owned()),
        ),
        ("name", FieldValue::String("first".to_owned())),
        ("name", FieldValue::String("second".to_owned())),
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
    ]);
    let result = validate_workflow_schema(&doc);
    assert_eq!(result, Err(ValidationError::DuplicateKey));
}

#[test]
fn validation_error_duplicate_key_display() {
    let err = ValidationError::DuplicateKey;
    assert_eq!(format!("{}", err), "DUPLICATE_KEY");
}

#[test]
fn validation_error_unknown_top_level_field_display() {
    let err = ValidationError::UnknownTopLevelField;
    assert_eq!(format!("{}", err), "UNKNOWN_TOP_LEVEL_FIELD");
}

#[test]
fn validation_error_unknown_step_field_display() {
    let err = ValidationError::UnknownStepField;
    assert_eq!(format!("{}", err), "UNKNOWN_STEP_FIELD");
}

#[test]
fn validation_error_missing_required_field_with_field() {
    let err = ValidationError::MissingRequiredField {
        field: "version".to_owned(),
    };
    assert_eq!(format!("{}", err), "MISSING_REQUIRED_FIELD: version");
}

#[test]
fn validation_error_invalid_version_with_version() {
    let err = ValidationError::InvalidVersion {
        version: "v2.0".to_owned(),
    };
    assert_eq!(format!("{}", err), "INVALID_VERSION: v2.0");
}

#[test]
fn validation_error_invalid_id_with_id() {
    let err = ValidationError::InvalidId {
        id: "bad-id".to_owned(),
    };
    assert_eq!(format!("{}", err), "INVALID_ID: bad-id");
}

#[test]
fn validation_error_reserved_id_with_id() {
    let err = ValidationError::ReservedId {
        id: "runtime".to_owned(),
    };
    assert_eq!(format!("{}", err), "RESERVED_ID: runtime");
}

#[test]
fn validation_error_duplicate_id_with_id() {
    let err = ValidationError::DuplicateId {
        id: "step1".to_owned(),
    };
    assert_eq!(format!("{}", err), "DUPLICATE_ID: step1");
}

#[test]
fn validation_error_multiple_step_primitives_display() {
    let err = ValidationError::MultipleStepPrimitives;
    assert_eq!(format!("{}", err), "MULTIPLE_STEP_PRIMITIVES");
}

#[test]
fn validation_error_missing_step_primitive_display() {
    let err = ValidationError::MissingStepPrimitive;
    assert_eq!(format!("{}", err), "MISSING_STEP_PRIMITIVE");
}

#[test]
fn validation_error_unsupported_trigger_with_trigger() {
    let err = ValidationError::UnsupportedTrigger {
        trigger: "http".to_owned(),
    };
    assert_eq!(format!("{}", err), "UNSUPPORTED_TRIGGER: http");
}

#[test]
fn validation_error_http_trigger_out_of_core_display() {
    let err = ValidationError::HttpTriggerOutOfCore;
    assert_eq!(format!("{}", err), "HTTP_TRIGGER_OUT_OF_CORE");
}

#[test]
fn validation_error_slot_reference_out_of_range_display() {
    let err = ValidationError::SlotReferenceOutOfRange {
        slot: 5,
        slot_count: 3,
        context: "output".to_owned(),
    };
    assert_eq!(
        format!("{}", err),
        "SLOT_REFERENCE_OUT_OF_RANGE: slot 5, slot_count 3, context output"
    );
}
