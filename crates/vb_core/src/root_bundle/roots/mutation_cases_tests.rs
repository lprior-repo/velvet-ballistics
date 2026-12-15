use crate::ids::{SlotIdx, StepIdx, WorkflowDigest};
use crate::root_bundle::OwnedRootBundle;
use crate::root_bundle::errors::{OwnedRootBundleError, ValueKind};
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStoreCheckpointV1;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledWorkflow, InputSlotKind, Nullability,
    Presence, ResourceContract, WorkflowParts,
};

fn workflow(slot_count: u16, input_slots: Vec<CompiledInputSlot>) -> CompiledWorkflow {
    CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        name: "roots-fixture".into(),
        digest: WorkflowDigest::from_bytes([7; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: input_slots.into_boxed_slice(),
    })
}

fn checkpoint() -> ValueStoreCheckpointV1 {
    ValueStoreCheckpointV1 {
        symbols: Vec::new(),
        lists: Vec::new(),
        list_taints: Vec::new(),
        objects: Vec::new(),
        blobs: Vec::new(),
        max_arena_entries: u64::from(ResourceContract::DEFAULT.max_slots),
    }
}

fn input(slot: u16, kind: InputSlotKind, constraint: CompiledInputConstraint) -> CompiledInputSlot {
    CompiledInputSlot {
        slot: SlotIdx::new(slot),
        kind,
        constraint,
    }
}

fn required() -> CompiledInputConstraint {
    CompiledInputConstraint::required()
}

fn optional() -> CompiledInputConstraint {
    let mut constraint = CompiledInputConstraint::required();
    constraint.presence = Presence::Optional;
    constraint
}

fn nullable() -> CompiledInputConstraint {
    let mut constraint = CompiledInputConstraint::required();
    constraint.nullability = Nullability::Nullable;
    constraint
}

fn roots(entries: Vec<(u16, SlotValue)>) -> Box<[(SlotIdx, SlotValue, Taint)]> {
    entries
        .into_iter()
        .map(|(slot, value)| (SlotIdx::new(slot), value, Taint::Clean))
        .collect()
}

fn build(
    wf: &CompiledWorkflow,
    entries: Vec<(u16, SlotValue)>,
) -> Result<OwnedRootBundle, OwnedRootBundleError> {
    OwnedRootBundle::new(roots(entries), checkpoint(), wf)
}

#[test]
fn valid_scalar_root_binds_to_its_slot() -> Result<(), Box<dyn std::error::Error>> {
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, required())]);
    let bundle = build(&wf, vec![(0, SlotValue::I64(1))])
        .ok()
        .ok_or("bundle")?;
    check_condition!(matches!(
        bundle.root(SlotIdx::new(0)),
        Some((SlotValue::I64(1), Taint::Clean))
    ));
    check_assert_eq!(bundle.input_slot_count(), 1);
    check_assert_eq!(bundle.input_slots(), wf.input_slots());
    Ok(())
}

#[test]
fn missing_required_root_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, required())]);
    let err = build(&wf, Vec::new()).err().ok_or("expected error")?;
    check_condition!(matches!(err, OwnedRootBundleError::RootSlotMissing { .. }));
    Ok(())
}

#[test]
fn optional_root_without_default_may_be_absent() -> Result<(), Box<dyn std::error::Error>> {
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, optional())]);
    let bundle = build(&wf, Vec::new())?;
    check_condition!(bundle.roots().is_empty());
    check_assert_eq!(bundle.input_slots(), wf.input_slots());
    Ok(())
}

#[test]
fn absent_optional_root_takes_its_default() -> Result<(), Box<dyn std::error::Error>> {
    let mut constraint = optional();
    constraint.default_value = Some(SlotValue::I64(5));
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, constraint)]);
    let bundle = build(&wf, Vec::new()).ok().ok_or("bundle")?;
    check_condition!(matches!(
        bundle.root(SlotIdx::new(0)),
        Some((SlotValue::I64(5), _))
    ));
    Ok(())
}

#[test]
fn required_root_with_default_is_not_missing() -> Result<(), Box<dyn std::error::Error>> {
    let mut constraint = required();
    constraint.default_value = Some(SlotValue::I64(9));
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, constraint)]);
    let bundle = build(&wf, Vec::new()).ok().ok_or("bundle")?;
    check_condition!(matches!(
        bundle.root(SlotIdx::new(0)),
        Some((SlotValue::I64(9), _))
    ));
    Ok(())
}

#[test]
fn root_beyond_frame_slot_count_is_out_of_range() {
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, required())]);
    let err = build(&wf, vec![(0, SlotValue::I64(1)), (1, SlotValue::I64(2))]).err();
    assert!(matches!(
        err,
        Some(OwnedRootBundleError::RootSlotOutOfRange { max: 1, .. })
    ));
}

#[test]
fn duplicate_root_slot_is_rejected() {
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, required())]);
    let err = build(&wf, vec![(0, SlotValue::I64(1)), (0, SlotValue::I64(2))]).err();
    assert!(matches!(
        err,
        Some(OwnedRootBundleError::RootSlotDuplicate { .. })
    ));
}

#[test]
fn root_without_input_slot_is_extra() {
    let wf = workflow(2, vec![input(0, InputSlotKind::I64, required())]);
    let err = build(&wf, vec![(0, SlotValue::I64(1)), (1, SlotValue::I64(2))]).err();
    assert!(matches!(
        err,
        Some(OwnedRootBundleError::RootSlotExtra { .. })
    ));
}

#[test]
fn mismatched_kind_reports_expected_and_actual() {
    let wf = workflow(1, vec![input(0, InputSlotKind::I64, required())]);
    let err = build(&wf, vec![(0, SlotValue::Bool(true))]).err();
    assert!(matches!(
        err,
        Some(OwnedRootBundleError::RootKindMismatch {
            expected: InputSlotKind::I64,
            actual: ValueKind::Bool,
            ..
        })
    ));
}

#[test]
fn matching_kinds_are_accepted() {
    let cases = [
        (InputSlotKind::Bool, SlotValue::Bool(true)),
        (InputSlotKind::I64, SlotValue::I64(1)),
        (InputSlotKind::Any, SlotValue::I64(1)),
        (InputSlotKind::Any, SlotValue::Bool(false)),
    ];
    for (kind, value) in cases {
        let wf = workflow(1, vec![input(0, kind, required())]);
        assert!(build(&wf, vec![(0, value)]).is_ok());
    }
}

#[test]
fn mismatched_kinds_are_rejected() {
    let cases = [
        (InputSlotKind::Bool, SlotValue::I64(1)),
        (InputSlotKind::I64, SlotValue::Bool(true)),
        (InputSlotKind::Null, SlotValue::I64(1)),
        (InputSlotKind::Bool, SlotValue::Null),
        (InputSlotKind::I64, SlotValue::Null),
    ];
    for (kind, value) in cases {
        let wf = workflow(1, vec![input(0, kind, required())]);
        assert!(matches!(
            build(&wf, vec![(0, value)]).err(),
            Some(OwnedRootBundleError::RootKindMismatch { .. })
        ));
    }
}

#[test]
fn null_is_accepted_only_for_nullable_slots() {
    let nullable_wf = workflow(1, vec![input(0, InputSlotKind::I64, nullable())]);
    assert!(build(&nullable_wf, vec![(0, SlotValue::Null)]).is_ok());
    let strict_wf = workflow(1, vec![input(0, InputSlotKind::I64, required())]);
    assert!(build(&strict_wf, vec![(0, SlotValue::Null)]).is_err());
}
