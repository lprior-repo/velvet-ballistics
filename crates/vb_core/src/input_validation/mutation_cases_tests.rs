use crate::input_validation::{InputValueIssue, validate_input_value, validate_scalar_input_value};
use crate::value_store::ValueStoreCheckpointV1;
use crate::workflow::source_metadata::{CompiledSecretRequirement, WorkflowSourceMetadata};
use crate::workflow::{CompiledWorkflow, ResourceContract, WorkflowParts};
use crate::{
    BlobId, CompiledInputConstraint, CompiledInputField, CompiledInputSlot, ExtraFields,
    InputDefaultValue, InputSlotKind, ListId, Nullability, ObjectField, ObjectId, SlotIdx,
    SlotValue, StepIdx, SymbolId, Taint, WorkflowDigest,
};

fn checkpoint() -> ValueStoreCheckpointV1 {
    ValueStoreCheckpointV1 {
        symbols: Vec::new(),
        lists: Vec::new(),
        list_taints: Vec::new(),
        objects: Vec::new(),
        blobs: Vec::new(),
        max_arena_entries: 0,
    }
}

fn slot_at(
    slot: SlotIdx,
    kind: InputSlotKind,
    constraint: CompiledInputConstraint,
) -> CompiledInputSlot {
    CompiledInputSlot {
        slot,
        kind,
        constraint,
    }
}

fn bounds(
    min: Option<i64>,
    max: Option<i64>,
    min_length: Option<i64>,
    max_length: Option<i64>,
    element: Option<InputSlotKind>,
) -> CompiledInputConstraint {
    CompiledInputConstraint {
        min,
        max,
        min_length,
        max_length,
        element,
        ..CompiledInputConstraint::unconstrained()
    }
}

fn field(
    name: &str,
    kind: InputSlotKind,
    constraint: CompiledInputConstraint,
) -> CompiledInputField {
    CompiledInputField {
        name: name.into(),
        kind,
        constraint,
    }
}

fn object_constraint(
    fields: Box<[CompiledInputField]>,
    extra: ExtraFields,
) -> CompiledInputConstraint {
    CompiledInputConstraint {
        fields: Some(fields),
        extra,
        ..CompiledInputConstraint::unconstrained()
    }
}

fn list_chain(levels: usize) -> Result<ValueStoreCheckpointV1, Box<dyn std::error::Error>> {
    let count = u32::try_from(levels)?;
    let mut cp = checkpoint();
    for level in 0..count {
        let item = match level.checked_add(1) {
            Some(next) if next < count => SlotValue::List(ListId::new(next)),
            _ => SlotValue::I64(7),
        };
        cp.lists.push(vec![item].into_boxed_slice());
        cp.list_taints.push(vec![Taint::Clean].into_boxed_slice());
    }
    Ok(cp)
}

fn workflow_with_secret_binding() -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let metadata = WorkflowSourceMetadata::try_new(
        Box::new([Box::from("req")]),
        Box::new([CompiledSecretRequirement::with_slot(
            SymbolId::new(0),
            SymbolId::new(0),
            SlotIdx::new(0),
        )]),
    )?;
    Ok(CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        name: Box::from("mutation_cases"),
        digest: WorkflowDigest::from_bytes([0x55; 32]),
        semantic_source_identity: None,
        source_metadata: Some(Box::new(metadata)),
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 2,
        symbols_count: 1,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::new([]),
    }))
}

#[test]
fn null_is_accepted_only_when_nullable() {
    let nullable = CompiledInputConstraint {
        nullability: Nullability::Nullable,
        ..CompiledInputConstraint::unconstrained()
    };
    let nullable_decl = slot_at(SlotIdx::new(0), InputSlotKind::I64, nullable);
    assert_eq!(
        validate_input_value(&nullable_decl, SlotValue::Null, 0, None),
        Ok(())
    );
    let strict_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::I64,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&strict_decl, SlotValue::Null, 0, None),
        Err(InputValueIssue::Kind)
    );
}

#[test]
fn kind_gate_matches_declared_kind_or_any() {
    let any_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Any,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&any_decl, SlotValue::Bool(true), 0, None),
        Ok(())
    );
    let i64_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::I64,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&i64_decl, SlotValue::I64(5), 0, None),
        Ok(())
    );
    assert_eq!(
        validate_input_value(&i64_decl, SlotValue::Bool(true), 0, None),
        Err(InputValueIssue::Kind)
    );
    let bool_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Bool,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&bool_decl, SlotValue::I64(5), 0, None),
        Err(InputValueIssue::Kind)
    );
}

#[test]
fn numeric_bounds_are_inclusive_at_both_ends() {
    let decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::I64,
        bounds(Some(5), Some(10), None, None, None),
    );
    assert_eq!(
        validate_input_value(&decl, SlotValue::I64(4), 0, None),
        Err(InputValueIssue::Bounds)
    );
    assert_eq!(
        validate_input_value(&decl, SlotValue::I64(5), 0, None),
        Ok(())
    );
    assert_eq!(
        validate_input_value(&decl, SlotValue::I64(10), 0, None),
        Ok(())
    );
    assert_eq!(
        validate_input_value(&decl, SlotValue::I64(11), 0, None),
        Err(InputValueIssue::Bounds)
    );
    let min_only = slot_at(
        SlotIdx::new(0),
        InputSlotKind::I64,
        bounds(Some(5), None, None, None, None),
    );
    assert_eq!(
        validate_input_value(&min_only, SlotValue::I64(4), 0, None),
        Err(InputValueIssue::Bounds)
    );
    assert_eq!(
        validate_input_value(&min_only, SlotValue::I64(5), 0, None),
        Ok(())
    );
    let max_only = slot_at(
        SlotIdx::new(0),
        InputSlotKind::I64,
        bounds(None, Some(10), None, None, None),
    );
    assert_eq!(
        validate_input_value(&max_only, SlotValue::I64(10), 0, None),
        Ok(())
    );
    assert_eq!(
        validate_input_value(&max_only, SlotValue::I64(11), 0, None),
        Err(InputValueIssue::Bounds)
    );
}

#[test]
fn symbol_payload_requires_checkpoint_and_respects_length_bounds() {
    let mut cp = checkpoint();
    cp.symbols.push("alpha".into());
    let value = SlotValue::Symbol(SymbolId::new(0));
    let plain = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Symbol,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(validate_input_value(&plain, value, 0, Some(&cp)), Ok(()));
    assert_eq!(
        validate_input_value(&plain, value, 0, None),
        Err(InputValueIssue::Payload)
    );
    let missing = SlotValue::Symbol(SymbolId::new(9));
    assert_eq!(
        validate_input_value(&plain, missing, 0, Some(&cp)),
        Err(InputValueIssue::Payload)
    );
    let long = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Symbol,
        bounds(None, None, Some(6), None, None),
    );
    assert_eq!(
        validate_input_value(&long, value, 0, Some(&cp)),
        Err(InputValueIssue::Bounds)
    );
    let short = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Symbol,
        bounds(None, None, None, Some(4), None),
    );
    assert_eq!(
        validate_input_value(&short, value, 0, Some(&cp)),
        Err(InputValueIssue::Bounds)
    );
    let exact = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Symbol,
        bounds(None, None, None, Some(5), None),
    );
    assert_eq!(validate_input_value(&exact, value, 0, Some(&cp)), Ok(()));
}

#[test]
fn list_elements_and_lengths_are_enforced() {
    let mut cp = checkpoint();
    cp.lists
        .push(vec![SlotValue::I64(1), SlotValue::I64(2)].into_boxed_slice());
    cp.list_taints
        .push(vec![Taint::Clean; 2].into_boxed_slice());
    let value = SlotValue::List(ListId::new(0));
    let any_element = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&any_element, value, 0, Some(&cp)),
        Ok(())
    );
    let i64_element = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        bounds(None, None, None, None, Some(InputSlotKind::I64)),
    );
    assert_eq!(
        validate_input_value(&i64_element, value, 0, Some(&cp)),
        Ok(())
    );
    let bool_element = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        bounds(None, None, None, None, Some(InputSlotKind::Bool)),
    );
    assert_eq!(
        validate_input_value(&bool_element, value, 0, Some(&cp)),
        Err(InputValueIssue::Element)
    );
    assert_eq!(
        validate_input_value(&any_element, value, 0, None),
        Err(InputValueIssue::Payload)
    );
    let missing = SlotValue::List(ListId::new(9));
    assert_eq!(
        validate_input_value(&any_element, missing, 0, Some(&cp)),
        Err(InputValueIssue::Payload)
    );
    let min_items = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        bounds(Some(3), None, None, None, None),
    );
    assert_eq!(
        validate_input_value(&min_items, value, 0, Some(&cp)),
        Err(InputValueIssue::Bounds)
    );
    let max_items = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        bounds(None, Some(1), None, None, None),
    );
    assert_eq!(
        validate_input_value(&max_items, value, 0, Some(&cp)),
        Err(InputValueIssue::Bounds)
    );
    let mut bool_cp = checkpoint();
    bool_cp
        .lists
        .push(vec![SlotValue::Bool(true)].into_boxed_slice());
    bool_cp
        .list_taints
        .push(vec![Taint::Clean].into_boxed_slice());
    let bool_value = SlotValue::List(ListId::new(0));
    assert_eq!(
        validate_input_value(&bool_element, bool_value, 0, Some(&bool_cp)),
        Ok(())
    );
}

#[test]
fn object_field_presence_rules() {
    let mut cp = checkpoint();
    cp.symbols.push("a".into());
    cp.objects
        .push(vec![ObjectField::clean(SymbolId::new(0), SlotValue::I64(1))].into_boxed_slice());
    cp.objects.push(Vec::new().into_boxed_slice());
    let present = SlotValue::Object(ObjectId::new(0));
    let empty = SlotValue::Object(ObjectId::new(1));
    let required_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(
            Box::new([field(
                "a",
                InputSlotKind::I64,
                CompiledInputConstraint::required(),
            )]),
            ExtraFields::Unspecified,
        ),
    );
    assert_eq!(
        validate_input_value(&required_decl, present, 0, Some(&cp)),
        Ok(())
    );
    let optional_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(
            Box::new([field(
                "a",
                InputSlotKind::I64,
                CompiledInputConstraint::unconstrained(),
            )]),
            ExtraFields::Unspecified,
        ),
    );
    assert_eq!(
        validate_input_value(&optional_decl, empty, 0, Some(&cp)),
        Ok(())
    );
    let required_absent_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(
            Box::new([field(
                "a",
                InputSlotKind::I64,
                CompiledInputConstraint::required(),
            )]),
            ExtraFields::Unspecified,
        ),
    );
    assert_eq!(
        validate_input_value(&required_absent_decl, empty, 0, Some(&cp)),
        Err(InputValueIssue::RequiredField)
    );
    let mut with_default = CompiledInputConstraint::required();
    with_default.default_value = Some(SlotValue::I64(7));
    let required_default_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(
            Box::new([field("a", InputSlotKind::I64, with_default)]),
            ExtraFields::Unspecified,
        ),
    );
    assert_eq!(
        validate_input_value(&required_default_decl, empty, 0, Some(&cp)),
        Err(InputValueIssue::RequiredField)
    );
    let mut cold = CompiledInputConstraint::unconstrained();
    cold.default_cold = Some(InputDefaultValue::I64(7));
    let optional_cold_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(
            Box::new([field("a", InputSlotKind::I64, cold)]),
            ExtraFields::Unspecified,
        ),
    );
    assert_eq!(
        validate_input_value(&optional_cold_decl, empty, 0, Some(&cp)),
        Err(InputValueIssue::RequiredField)
    );
    let mut with_value = CompiledInputConstraint::unconstrained();
    with_value.default_value = Some(SlotValue::I64(7));
    let optional_default_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(
            Box::new([field("a", InputSlotKind::I64, with_value)]),
            ExtraFields::Unspecified,
        ),
    );
    assert_eq!(
        validate_input_value(&optional_default_decl, empty, 0, Some(&cp)),
        Err(InputValueIssue::RequiredField)
    );
}

#[test]
fn extra_field_policy_is_enforced_when_rejecting() {
    let mut cp = checkpoint();
    cp.symbols.push("a".into());
    cp.symbols.push("b".into());
    cp.objects
        .push(vec![ObjectField::clean(SymbolId::new(0), SlotValue::I64(1))].into_boxed_slice());
    cp.objects.push(
        vec![
            ObjectField::clean(SymbolId::new(0), SlotValue::I64(1)),
            ObjectField::clean(SymbolId::new(1), SlotValue::I64(2)),
        ]
        .into_boxed_slice(),
    );
    let only_a = SlotValue::Object(ObjectId::new(0));
    let with_b = SlotValue::Object(ObjectId::new(1));
    let fields = || {
        Box::new([field(
            "a",
            InputSlotKind::I64,
            CompiledInputConstraint::unconstrained(),
        )])
    };
    let reject_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(fields(), ExtraFields::Reject),
    );
    assert_eq!(
        validate_input_value(&reject_decl, only_a, 0, Some(&cp)),
        Ok(())
    );
    let allow_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(fields(), ExtraFields::Allow),
    );
    assert_eq!(
        validate_input_value(&allow_decl, with_b, 0, Some(&cp)),
        Ok(())
    );
    let unspecified_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(fields(), ExtraFields::Unspecified),
    );
    assert_eq!(
        validate_input_value(&unspecified_decl, with_b, 0, Some(&cp)),
        Ok(())
    );
    let reject_extra_decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Object,
        object_constraint(fields(), ExtraFields::Reject),
    );
    assert_eq!(
        validate_input_value(&reject_extra_decl, with_b, 0, Some(&cp)),
        Err(InputValueIssue::ExtraField)
    );
}

#[test]
fn blob_payload_requires_checkpoint_entry() {
    let mut cp = checkpoint();
    cp.blobs.push(bytes::Bytes::from_static(b"payload"));
    let value = SlotValue::Blob(BlobId::new(0));
    let decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Blob,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(validate_input_value(&decl, value, 0, Some(&cp)), Ok(()));
    assert_eq!(
        validate_input_value(&decl, value, 0, None),
        Err(InputValueIssue::Payload)
    );
    let empty = checkpoint();
    assert_eq!(
        validate_input_value(&decl, value, 0, Some(&empty)),
        Err(InputValueIssue::Payload)
    );
    let missing = SlotValue::Blob(BlobId::new(9));
    assert_eq!(
        validate_input_value(&decl, missing, 0, Some(&cp)),
        Err(InputValueIssue::Payload)
    );
}

#[test]
fn nesting_depth_boundary_is_sixty_four() -> Result<(), Box<dyn std::error::Error>> {
    let decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        CompiledInputConstraint::unconstrained(),
    );
    let ok_cp = list_chain(64)?;
    check_assert_eq!(
        validate_input_value(&decl, SlotValue::List(ListId::new(0)), 0, Some(&ok_cp)),
        Ok(())
    );
    let deep_cp = list_chain(65)?;
    check_assert_eq!(
        validate_input_value(&decl, SlotValue::List(ListId::new(0)), 0, Some(&deep_cp)),
        Err(InputValueIssue::DepthExceeded)
    );
    Ok(())
}

#[test]
fn visited_capacity_boundary_accepts_exactly_one_million() {
    let mut cp = checkpoint();
    cp.lists
        .push(vec![SlotValue::I64(0); 999_999].into_boxed_slice());
    cp.list_taints
        .push(vec![Taint::Clean; 999_999].into_boxed_slice());
    let decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&decl, SlotValue::List(ListId::new(0)), 0, Some(&cp)),
        Ok(())
    );
}

#[test]
fn visited_capacity_rejects_one_past_one_million() {
    let mut cp = checkpoint();
    cp.lists.push(
        (1..=16)
            .map(|id| SlotValue::List(ListId::new(id)))
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    cp.list_taints
        .push(vec![Taint::Clean; 16].into_boxed_slice());
    for _ in 0..16 {
        cp.lists
            .push(vec![SlotValue::I64(0); 62_499].into_boxed_slice());
        cp.list_taints
            .push(vec![Taint::Clean; 62_499].into_boxed_slice());
    }
    let decl = slot_at(
        SlotIdx::new(0),
        InputSlotKind::List,
        CompiledInputConstraint::unconstrained(),
    );
    assert_eq!(
        validate_input_value(&decl, SlotValue::List(ListId::new(0)), 0, Some(&cp)),
        Err(InputValueIssue::Capacity)
    );
}

#[test]
fn secret_binding_gates_scalar_payloads() -> Result<(), Box<dyn std::error::Error>> {
    let workflow = workflow_with_secret_binding()?;
    let other = slot_at(
        SlotIdx::new(1),
        InputSlotKind::I64,
        CompiledInputConstraint::unconstrained(),
    );
    check_assert_eq!(
        validate_scalar_input_value(&other, SlotValue::I64(1), &workflow),
        Ok(())
    );
    let bound = slot_at(
        SlotIdx::new(0),
        InputSlotKind::I64,
        CompiledInputConstraint::unconstrained(),
    );
    check_assert_eq!(
        validate_scalar_input_value(&bound, SlotValue::I64(1), &workflow),
        Err(InputValueIssue::Payload)
    );
    let symbol_bound = slot_at(
        SlotIdx::new(0),
        InputSlotKind::Symbol,
        CompiledInputConstraint::unconstrained(),
    );
    check_assert_eq!(
        validate_scalar_input_value(
            &symbol_bound,
            SlotValue::Symbol(SymbolId::new(0)),
            &workflow
        ),
        Ok(())
    );
    Ok(())
}
