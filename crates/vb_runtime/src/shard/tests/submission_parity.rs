use std::error::Error;

use vb_core::SlotValue;
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, RunId, SlotIdx};

use super::{Shard, ShardCommand, finished_workflow, small_config, suspended_workflow};
use crate::journal::{RuntimeJournalEvent, SharedRuntimeJournal, VolatileRuntimeJournal};
use vb_core::workflow::node;

#[test]
fn submit_empty_caps_no_fabrication() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let run = RunId::new(1);
    let workflow = finished_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing fixture"))?;

    shard.enqueue(ShardCommand::Submit {
        run,
        workflow,
        caps: CapabilitySet::empty(),
    })?;

    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = journal.snapshot()?;
    let admissions: Vec<CapabilitySet> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeJournalEvent::RunAdmission { admission } if admission.run_id() == run => {
                Some(admission.granted_capabilities().clone())
            }
            _ => None,
        })
        .collect();

    proptest::prop_assert_eq!(admissions, vec![CapabilitySet::empty()]);

    Ok(())
}

#[test]
fn submit_with_inputs_empty_caps_no_fabrication() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let run = RunId::new(2);
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing fixture"))?;

    shard.enqueue(ShardCommand::SubmitWithInputs {
        run,
        workflow,
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]),
        caps: CapabilitySet::empty(),
    })?;

    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = journal.snapshot()?;
    let admissions: Vec<CapabilitySet> = events
        .iter()
        .filter_map(|event| match event {
            RuntimeJournalEvent::RunAdmission { admission } if admission.run_id() == run => {
                Some(admission.granted_capabilities().clone())
            }
            _ => None,
        })
        .collect();

    proptest::prop_assert_eq!(admissions, vec![CapabilitySet::empty()]);

    Ok(())
}

#[test]
fn submit_with_contracts_empty_caps_denied() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let run = RunId::new(3);
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing fixture"))?;

    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]),
        caps: CapabilitySet::empty(),
        action_contracts: super::test_fixtures::contracts_through(ActionId::new(0)),
    })?;

    proptest::prop_assert_eq!(
        shard.tick(),
        Err(crate::RuntimeError::AdmissionCapabilityDenied {
            action: ActionId::new(0),
            required: vb_core::capability::Capability::new(
                "__contract_required__".into(),
                ActionId::new(0),
            ),
            granted: CapabilitySet::empty(),
        }),
    );

    let events = journal.snapshot()?;
    proptest::prop_assert_eq!(events.len(), 0);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 0);

    Ok(())
}

fn nop_then_do() -> Result<vb_core::workflow::CompiledWorkflow, Box<dyn Error>> {
    let nop_node = node(
        vb_core::ids::StepIdx::ZERO,
        super::CompiledNodeKind::Nop,
        None,
        Some(vb_core::ids::StepIdx::new(1)),
    );
    let do_node = node(
        vb_core::ids::StepIdx::new(1),
        super::CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(vb_core::ids::StepIdx::new(2)),
    );
    let finish = node(
        vb_core::ids::StepIdx::new(2),
        super::CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = super::WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("nop_then_do"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([nop_node, do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: vb_core::ids::StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: super::ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).map_err(Into::into)
}

#[test]
fn bare_submit_no_input_fabrication() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();

    let mut config = small_config();
    config.step_budget_per_tick = 1;

    let mut shard = Shard::new_with_journal(config, shared)?;

    let run = RunId::new(10);
    let workflow = nop_then_do()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    let caps = super::test_fixtures::contract_capability_for(ActionId::new(0));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow,
            caps: caps.clone(),
        }),
        Err(crate::RuntimeError::UnsupportedOperation {
            operation: "input_schema_mismatch"
        })
    );

    proptest::prop_assert_eq!(
        shard.handle_resume(run),
        Err(crate::shard::ResumeError::RunIdNotFound { run_id: run }),
    );
    proptest::prop_assert_eq!(journal.snapshot()?, Vec::<RuntimeJournalEvent>::new());
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 0);
    Ok(())
}

#[test]
fn submit_with_inputs_no_fabrication() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();

    let mut config = small_config();
    config.step_budget_per_tick = 1;

    let mut shard = Shard::new_with_journal(config, shared)?;

    let run = RunId::new(11);
    let workflow = nop_then_do()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

    let caps = super::test_fixtures::contract_capability_for(ActionId::new(0));

    shard.enqueue(ShardCommand::SubmitWithInputs {
        run,
        workflow,
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]),
        caps: caps.clone(),
    })?;

    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let state = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state missing"))?;

    proptest::prop_assert_eq!(state.frame.read_slot(SlotIdx::ZERO), Ok(&SlotValue::I64(7)));

    proptest::prop_assert_eq!(state.action_contracts.len(), 0);

    proptest::prop_assert_eq!(
        state
            .admission
            .as_ref()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing admission"))?
            .granted_capabilities(),
        &caps
    );

    Ok(())
}
