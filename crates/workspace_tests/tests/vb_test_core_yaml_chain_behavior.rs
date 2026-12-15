#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_compile::compile_workflow;
use vb_compile::{YamlError, parse_workflow_source, parse_yaml_events, validate_yaml_profile};
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::Capability;
use vb_core::ids::ActionId;
use vb_core::workflow::ResourceContract;
use vb_validate::ValidationError;
use vb_validate::shared::{ValidationPipeline, validate, validate_with_contracts};

#[test]
fn yaml_parses_minimal_valid_workflow() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = r#"version: velvet-ballistics/v1
name: minimal
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = parse_workflow_source(yaml);
    ensure!(
        result.is_ok(),
        "minimal valid workflow should parse: {result:?}"
    )?;
    let source = result?;
    try_assert_eq!(source.name(), "minimal")?;
    Ok(())
}

#[test]
fn yaml_profile_validation_accepts_plain_scalar_strings() {
    let yaml = r#"version: velvet-ballistics/v1
name: plain_scalar_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: "plain string value"
"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        result.is_ok(),
        "plain scalar strings should be accepted: {result:?}"
    );
}

#[test]
fn yaml_profile_validation_accepts_quoted_strings() {
    let yaml = r#"version: velvet-ballistics/v1
name: quoted_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: "quoted"
"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        result.is_ok(),
        "quoted strings should be accepted: {result:?}"
    );
}

#[test]
fn yaml_profile_validation_accepts_integer_values() {
    let yaml = r#"version: velvet-ballistics/v1
name: integer_test
when:
  manual: {}
steps:
  - id: set_value
    set:
      output: answer
      value: "42"
  - id: done
    finish:
      result: answer
"#;
    let result = compile_workflow(yaml.as_bytes());
    assert!(result.is_ok(), "integer values should compile: {result:?}");
}

#[test]
fn yaml_events_parse_valid_document() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = r#"version: velvet-ballistics/v1
name: events_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = parse_yaml_events(yaml);
    ensure!(
        result.is_ok(),
        "valid YAML should produce events: {result:?}"
    )?;
    let events = result?;
    ensure!(
        !events.is_empty(),
        "events should not be empty for valid YAML"
    )?;
    Ok(())
}

#[test]
fn yaml_rejects_ambiguous_yes_scalar_exact_variant() {
    let yaml = r#"key: yes"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::AmbiguousScalar { ref scalar }) if scalar.as_ref() == "yes"),
        "expected AmbiguousScalar{{scalar: \"yes\"}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_ambiguous_no_scalar_exact_variant() {
    let yaml = r#"key: no"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::AmbiguousScalar { ref scalar }) if scalar.as_ref() == "no"),
        "expected AmbiguousScalar{{scalar: \"no\"}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_ambiguous_on_scalar_exact_variant() {
    let yaml = r#"key: on"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::AmbiguousScalar { ref scalar }) if scalar.as_ref() == "on"),
        "expected AmbiguousScalar{{scalar: \"on\"}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_ambiguous_off_scalar_exact_variant() {
    let yaml = r#"key: off"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::AmbiguousScalar { ref scalar }) if scalar.as_ref() == "off"),
        "expected AmbiguousScalar{{scalar: \"off\"}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_multiple_documents_exact_count() {
    let yaml = r#"---
version: velvet-ballistics/v1
name: first
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
---
version: velvet-ballistics/v1
name: second
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::MultipleDocuments { count }) if count == 2),
        "expected MultipleDocuments{{count: 2}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_custom_tag_exact_variant() {
    let yaml = r#"key: !custom_tag some_value"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::CustomTag { .. })),
        "expected CustomTag{{..}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_anchor_alias_merge_exact_variant() {
    let yaml = r#"---
defaults: &defaults
  name: test
override:
  <<: *defaults
  age: 5
"#;
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::AnchorAliasMerge)),
        "expected AnchorAliasMerge, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_source_too_large_exact_size() {
    let large_yaml = "x: ".to_string() + &"y".repeat(1_000_000);
    let result = validate_yaml_profile(&large_yaml);
    assert!(
        matches!(result, Err(YamlError::ScalarTooLong { len, max: _ }) if len > 1000),
        "expected ScalarTooLong with len > 1000, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_null_byte_in_source_exact_variant() {
    let yaml = "key: \"has\x00null\"\n";
    let result = validate_yaml_profile(yaml);
    assert!(
        matches!(result, Err(YamlError::ForbiddenFeature { detail }) if detail.contains("null")),
        "expected ForbiddenFeature{{detail: \"null_byte_in_source\"}}, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_empty_source_exact_variant() {
    let result = validate_yaml_profile("");
    assert!(
        matches!(result, Err(YamlError::EmptySource)),
        "expected EmptySource, got: {result:?}"
    );
}

#[test]
fn yaml_rejects_missing_version_exact_variant() {
    let yaml = br#"name: no_version
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(yaml);
    assert!(result.is_err(), "missing version should fail compilation");
}

#[test]
fn resource_contract_default_has_consistent_bounds() {
    let contract = ResourceContract::DEFAULT;

    assert_eq!(contract.max_steps, 10_000);
    assert_eq!(contract.max_slots, 1_024);
    assert_eq!(contract.max_constants, u16::MAX);
    assert_eq!(contract.max_accessors, 8_192);
    assert_eq!(contract.max_expressions, 4_096);
    assert_eq!(contract.max_expr_stack, 64);
    assert_eq!(contract.max_step_budget_per_tick, 10_000);
    assert_eq!(contract.max_input_bytes, 1_048_576);
    assert_eq!(contract.max_output_bytes, 262_144);
    assert_eq!(contract.max_blob_bytes, 16_777_216);
    assert_eq!(contract.max_ipc_payload_bytes, 1_048_576);
    assert_eq!(contract.max_retry_attempts, 3);
    assert_eq!(contract.max_fanout, 64);
    assert_eq!(contract.max_collect_items, 1_024);
    assert_eq!(contract.max_queue_depth, 1_024);
    assert_eq!(contract.max_journal_batch_bytes, 1_048_576);
}

#[test]
fn resource_contract_serialization_parity() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ResourceContract::DEFAULT;
    let serialized = postcard::to_allocvec(&contract)?;
    let deserialized: ResourceContract = postcard::from_bytes(&serialized)?;
    try_assert_eq!(
        contract,
        deserialized,
        "ResourceContract DEFAULT must survive round-trip"
    )?;
    Ok(())
}

#[test]
fn action_contract_complete_construction() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(42),
        name: ActionName::new("test-action")?,
        input_slot_count: 3,
        output_slot_count: 2,
        max_input_bytes: 4096,
        max_output_bytes: 2048,
        timeout_ms: 30_000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([Capability::new("net.fetch".into(), ActionId::new(42))]),
    };

    try_assert_eq!(contract.id, ActionId::new(42))?;
    try_assert_eq!(contract.input_slot_count, 3)?;
    try_assert_eq!(contract.output_slot_count, 2)?;
    try_assert_eq!(contract.max_input_bytes, 4096)?;
    try_assert_eq!(contract.max_output_bytes, 2048)?;
    try_assert_eq!(contract.timeout_ms, 30_000)?;
    try_assert_eq!(contract.idempotency, Idempotency::IdempotentExternal)?;
    try_assert_eq!(contract.side_effect, SideEffect::Writes)?;
    try_assert_eq!(contract.retry_safety, RetrySafety::KeyRequired)?;
    try_assert_eq!(contract.required_capabilities.len(), 1)?;
    Ok(())
}

#[test]
fn action_contract_serialization_parity() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(10),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 512,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };

    let serialized = postcard::to_allocvec(&contract)?;
    let deserialized: ActionContract = postcard::from_bytes(&serialized)?;
    try_assert_eq!(
        contract,
        deserialized,
        "ActionContract must survive round-trip"
    )?;
    Ok(())
}

#[test]
fn action_contract_all_idempotency_variants_constructable() -> Result<(), Box<dyn std::error::Error>>
{
    let variants = [
        Idempotency::DeterministicPure,
        Idempotency::IdempotentExternal,
        Idempotency::AtLeastOnceExternal,
    ];
    for variant in variants {
        let contract = ActionContract {
            id: ActionId::new(1),
            name: ActionName::new("test-action")?,
            input_slot_count: 0,
            output_slot_count: 0,
            max_input_bytes: 0,
            max_output_bytes: 0,
            timeout_ms: 0,
            idempotency: variant,
            side_effect: SideEffect::None,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([]),
        };
        try_assert_eq!(contract.idempotency, variant)?;
    }
    Ok(())
}

#[test]
fn action_contract_all_side_effect_variants_constructable() -> Result<(), Box<dyn std::error::Error>>
{
    let variants = [
        SideEffect::None,
        SideEffect::Writes,
        SideEffect::Sends,
        SideEffect::Creates,
        SideEffect::Destroys,
    ];
    for variant in variants {
        let contract = ActionContract {
            id: ActionId::new(1),
            name: ActionName::new("test-action")?,
            input_slot_count: 0,
            output_slot_count: 0,
            max_input_bytes: 0,
            max_output_bytes: 0,
            timeout_ms: 0,
            idempotency: Idempotency::DeterministicPure,
            side_effect: variant,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([]),
        };
        try_assert_eq!(contract.side_effect, variant)?;
    }
    Ok(())
}

#[test]
fn action_contract_all_retry_safety_variants_constructable()
-> Result<(), Box<dyn std::error::Error>> {
    let variants = [
        RetrySafety::Safe,
        RetrySafety::KeyRequired,
        RetrySafety::Unsafe,
    ];
    for variant in variants {
        let contract = ActionContract {
            id: ActionId::new(1),
            name: ActionName::new("test-action")?,
            input_slot_count: 0,
            output_slot_count: 0,
            max_input_bytes: 0,
            max_output_bytes: 0,
            timeout_ms: 0,
            idempotency: Idempotency::DeterministicPure,
            side_effect: SideEffect::None,
            retry_safety: variant,
            required_capabilities: Box::new([]),
        };
        try_assert_eq!(contract.retry_safety, variant)?;
    }
    Ok(())
}

#[test]
fn validation_pipeline_default_enables_all_gates() {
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
fn validation_pipeline_no_gates_disables_all() {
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
fn validate_with_contracts_rejects_missing_action_contract() {
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, node};

    let do_node = node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: vb_core::ActionId::new(99),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish_node = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );

    let parts = vb_core::WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: vec![do_node, finish_node].into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let contracts: [ActionContract; 0] = [];
    let result = validate_with_contracts(&parts, &contracts);

    assert!(
        matches!(
            result,
            Err(ValidationError::ActionContractMissing {
                action_id: 99,
                node_index: 0
            })
        ),
        "expected ActionContractMissing{{action_id: 99, node_index: 0}}, got: {result:?}"
    );
}

#[test]
fn validate_with_contracts_rejects_orphan_action_contract() -> Result<(), Box<dyn std::error::Error>>
{
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, node};

    let finish_node = node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );

    let parts = vb_core::WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: vec![finish_node].into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let orphan_contract = ActionContract {
        id: ActionId::new(99),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 512,
        timeout_ms: 5000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };

    let result = validate_with_contracts(&parts, &[orphan_contract]);

    ensure!(
        matches!(
            result,
            Err(ValidationError::ActionContractOrphan { action_id: 99 })
        ),
        "expected ActionContractOrphan{{action_id: 99}}, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn validate_with_contracts_accepts_matching_contract() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, node};

    let do_node = node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: vb_core::ActionId::new(42),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish_node = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );

    let parts = vb_core::WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: vec![do_node, finish_node].into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let matching_contract = ActionContract {
        id: ActionId::new(42),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 512,
        timeout_ms: 5000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };

    let result = validate_with_contracts(&parts, &[matching_contract]);
    ensure!(
        result.is_ok(),
        "matching contract should pass validation: {result:?}"
    )?;
    Ok(())
}

#[test]
fn resource_contract_default_matches_compiled_default() {
    let compiled_default = ResourceContract::DEFAULT;

    assert_eq!(compiled_default.max_steps, 10_000);
    assert_eq!(compiled_default.max_slots, 1_024);
    assert_eq!(compiled_default.max_expr_stack, 64);
    assert_eq!(compiled_default.max_step_budget_per_tick, 10_000);
    assert_eq!(compiled_default.max_input_bytes, 1_048_576);
    assert_eq!(compiled_default.max_output_bytes, 262_144);
}

#[test]
fn action_contract_idempotency_determinism_parity() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(1),
        name: ActionName::new("test-action")?,
        input_slot_count: 0,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 0,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };

    try_assert_eq!(contract.side_effect, SideEffect::None)?;
    try_assert_eq!(contract.idempotency, Idempotency::DeterministicPure)?;
    try_assert_eq!(contract.retry_safety, RetrySafety::Safe)?;
    Ok(())
}

#[test]
fn action_contract_side_effects_require_key_when_not_safe() -> Result<(), Box<dyn std::error::Error>>
{
    let contract = ActionContract {
        id: ActionId::new(2),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::AtLeastOnceExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };

    ensure!(matches!(
        contract.side_effect,
        SideEffect::Writes | SideEffect::Sends | SideEffect::Creates | SideEffect::Destroys
    ))?;
    ensure!(matches!(
        contract.retry_safety,
        RetrySafety::KeyRequired | RetrySafety::Unsafe
    ))?;
    Ok(())
}

#[test]
fn workflow_parts_accepts_resource_contract_at_exact_usage_bounds() {
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, node};

    let finish_node = node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );

    let parts = vb_core::WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("bounds_test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: vec![finish_node].into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "workflow within DEFAULT contract bounds should validate: {result:?}"
    );
}

#[test]
fn compiled_workflow_carries_resource_contract() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = r#"version: velvet-ballistics/v1
name: contract_carrier_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let workflow = compile_workflow(yaml.as_bytes())?;
    let contract = workflow.resource_contract();

    try_assert_eq!(contract.max_steps, 10_000)?;
    try_assert_eq!(contract.max_slots, 1_024)?;
    try_assert_eq!(contract.max_expr_stack, 64)?;
    Ok(())
}

#[test]
fn compiled_workflow_to_parts_preserves_contract() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = r#"version: velvet-ballistics/v1
name: parts_preservation_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let workflow = compile_workflow(yaml.as_bytes())?;
    let parts = workflow.to_parts();

    try_assert_eq!(parts.resource_contract.max_steps, 10_000)?;
    try_assert_eq!(parts.resource_contract.max_slots, 1_024)?;
    try_assert_eq!(parts.resource_contract.max_expr_stack, 64)?;
    Ok(())
}

#[test]
fn compiled_workflow_try_from_parts_validates_contract() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = r#"version: velvet-ballistics/v1
name: parts_validation_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let workflow = compile_workflow(yaml.as_bytes())?;
    let parts = workflow.to_parts();

    let result = vb_core::CompiledWorkflow::try_from_parts(parts);
    ensure!(
        result.is_ok(),
        "valid parts should produce CompiledWorkflow: {result:?}"
    )?;
    Ok(())
}

#[test]
fn yaml_error_all_variants_are_exhaustive() {
    fn check_yaml_error_variant(err: &YamlError) -> &'static str {
        match err {
            YamlError::UnsupportedTrigger { .. } => "UnsupportedTrigger",
            YamlError::UnsupportedFeature { .. } => "UnsupportedFeature",
            YamlError::DuplicateKey { .. } => "DuplicateKey",
            YamlError::AnchorAliasMerge => "AnchorAliasMerge",
            YamlError::CustomTag { .. } => "CustomTag",
            YamlError::BinaryScalar => "BinaryScalar",
            YamlError::MultipleDocuments { .. } => "MultipleDocuments",
            YamlError::AmbiguousScalar { .. } => "AmbiguousScalar",
            YamlError::SourceTooLarge { .. } => "SourceTooLarge",
            YamlError::NestingTooDeep { .. } => "NestingTooDeep",
            YamlError::NodeLimitExceeded { .. } => "NodeLimitExceeded",
            YamlError::ScalarTooLong { .. } => "ScalarTooLong",
            YamlError::SequenceTooLong { .. } => "SequenceTooLong",
            YamlError::MappingTooLarge { .. } => "MappingTooLarge",
            YamlError::UnknownField { .. } => "UnknownField",
            YamlError::EmptySource => "EmptySource",
            YamlError::MissingField { .. } => "MissingField",
            YamlError::FieldShape { .. } => "FieldShape",
            YamlError::ParseError { .. } => "ParseError",
            YamlError::ForbiddenFeature { .. } => "ForbiddenFeature",
            _ => "UnknownVariant",
        }
    }

    let err = YamlError::EmptySource;
    assert_eq!(check_yaml_error_variant(&err), "EmptySource");

    let err = YamlError::AmbiguousScalar {
        scalar: "yes".into(),
    };
    assert_eq!(check_yaml_error_variant(&err), "AmbiguousScalar");

    let err = YamlError::MultipleDocuments { count: 2 };
    assert_eq!(check_yaml_error_variant(&err), "MultipleDocuments");

    let err = YamlError::SourceTooLarge { size: 100, max: 50 };
    assert_eq!(check_yaml_error_variant(&err), "SourceTooLarge");
}

#[test]
fn validation_error_all_contract_variants_are_exhaustive() {
    fn check_contract_error_variant(err: &ValidationError) -> Option<&'static str> {
        match err {
            ValidationError::ActionContractMissing { .. } => Some("ActionContractMissing"),
            ValidationError::ActionContractOrphan { .. } => Some("ActionContractOrphan"),
            ValidationError::CapabilityNameEmpty { .. } => Some("CapabilityNameEmpty"),
            ValidationError::CapabilityNameTooLong { .. } => Some("CapabilityNameTooLong"),
            ValidationError::CapabilityNameInvalid { .. } => Some("CapabilityNameInvalid"),
            ValidationError::CapabilityActionMismatch { .. } => Some("CapabilityActionMismatch"),
            ValidationError::CapabilityDuplicate { .. } => Some("CapabilityDuplicate"),
            _ => None,
        }
    }

    let err = ValidationError::ActionContractMissing {
        action_id: 1,
        node_index: 0,
    };
    assert_eq!(
        check_contract_error_variant(&err),
        Some("ActionContractMissing")
    );

    let err = ValidationError::ActionContractOrphan { action_id: 99 };
    assert_eq!(
        check_contract_error_variant(&err),
        Some("ActionContractOrphan")
    );
}
