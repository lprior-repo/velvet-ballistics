use super::Binding;
use crate::ids::{SlotIdx, StepIdx, WorkflowDigest};
use crate::workflow::source_metadata::WorkflowSourceMetadata;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledWorkflow, InputSlotKind, ResourceContract,
    WorkflowParts,
};

fn input(kind: InputSlotKind) -> CompiledInputSlot {
    CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind,
        constraint: CompiledInputConstraint::required(),
    }
}

fn workflow(
    slot_count: u16,
    digest: u8,
    input_slots: Vec<CompiledInputSlot>,
    contract: ResourceContract,
) -> CompiledWorkflow {
    CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        name: "binding-fixture".into(),
        digest: WorkflowDigest::from_bytes([digest; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: contract,
        step_names: Box::new([]),
        input_slots: input_slots.into_boxed_slice(),
    })
}

fn base() -> CompiledWorkflow {
    workflow(
        3,
        7,
        vec![input(InputSlotKind::I64)],
        ResourceContract::DEFAULT,
    )
}

#[test]
fn binding_reports_the_workflow_shape() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    check_assert_eq!(binding.slot_count(), 3);
    check_assert_eq!(binding.input_slots().len(), 1);
    check_condition!(matches!(
        binding.input_slots().first().map(|slot| slot.kind),
        Some(InputSlotKind::I64)
    ));
    check_condition!(binding.workflow_digest() == WorkflowDigest::from_bytes([7; 32]));
    check_condition!(binding.resource_contract() == &ResourceContract::DEFAULT);
    Ok(())
}

fn with_metadata(symbol: &str) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let metadata = WorkflowSourceMetadata::try_new(Box::new([Box::from(symbol)]), Box::new([]))?;
    Ok(CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        name: "binding-fixture".into(),
        digest: WorkflowDigest::from_bytes([7; 32]),
        semantic_source_identity: None,
        source_metadata: Some(Box::new(metadata)),
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::new([input(InputSlotKind::I64)]),
    }))
}

#[test]
fn binding_rejects_workflow_with_different_source_metadata()
-> Result<(), Box<dyn std::error::Error>> {
    let bound = with_metadata("alpha")?;
    let binding = Binding::new(&bound).ok().ok_or("binding")?;
    check_condition!(binding.matches(&with_metadata("alpha")?));
    check_condition!(!binding.matches(&with_metadata("beta")?));
    check_condition!(!binding.matches(&base()));
    let unbound = Binding::new(&base()).ok().ok_or("binding")?;
    check_condition!(!unbound.matches(&bound));
    Ok(())
}

#[test]
fn identical_workflow_matches_its_binding() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    check_condition!(binding.matches(&wf));
    Ok(())
}

#[test]
fn different_digest_does_not_match() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    let other = workflow(
        3,
        8,
        vec![input(InputSlotKind::I64)],
        ResourceContract::DEFAULT,
    );
    check_condition!(!binding.matches(&other));
    Ok(())
}

#[test]
fn different_slot_count_does_not_match() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    let other = workflow(
        4,
        7,
        vec![input(InputSlotKind::I64)],
        ResourceContract::DEFAULT,
    );
    check_condition!(!binding.matches(&other));
    Ok(())
}

#[test]
fn different_input_slot_count_does_not_match() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    let other = workflow(3, 7, Vec::new(), ResourceContract::DEFAULT);
    check_condition!(!binding.matches(&other));
    Ok(())
}

#[test]
fn different_input_slot_kind_does_not_match() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    let other = workflow(
        3,
        7,
        vec![input(InputSlotKind::Bool)],
        ResourceContract::DEFAULT,
    );
    check_condition!(!binding.matches(&other));
    Ok(())
}

#[test]
fn different_resource_contract_does_not_match() -> Result<(), Box<dyn std::error::Error>> {
    let wf = base();
    let binding = Binding::new(&wf).ok().ok_or("binding")?;
    let contract = ResourceContract {
        max_slots: 7,
        ..ResourceContract::DEFAULT
    };
    let other = workflow(3, 7, vec![input(InputSlotKind::I64)], contract);
    check_condition!(!binding.matches(&other));
    Ok(())
}
