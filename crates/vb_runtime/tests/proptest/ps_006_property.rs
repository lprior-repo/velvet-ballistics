//! PS-006 proptest: Slot validation for timer nodes (POB-vb-fzgdn-026)
//! Production binding: crates/vb_runtime/src/shard/helpers.rs timer_registration_required
//!
//! Property: timer_registration_required returns correct bool for various node types.

use proptest::prelude::*;
use vb_core::frame::RunFrame;
use vb_core::ids::{ActionId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};
use vb_runtime::shard::RunState;
use vb_runtime::shard::helpers::timer_registration_required;

fn wait_until_wf() -> Result<CompiledWorkflow, TestCaseError> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("wait"),
        digest: WorkflowDigest::from_bytes([0xEE; 32]),
        nodes: Box::from([node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    CompiledWorkflow::try_from_parts(parts).map_err(|e| TestCaseError::fail(format!("wf: {e:?}")))
}

fn do_wf() -> Result<CompiledWorkflow, TestCaseError> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("do"),
        digest: WorkflowDigest::from_bytes([0xFF; 32]),
        nodes: Box::from([node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    CompiledWorkflow::try_from_parts(parts).map_err(|e| TestCaseError::fail(format!("wf: {e:?}")))
}

fn make_state(wf: CompiledWorkflow) -> Result<RunState, TestCaseError> {
    let frame = RunFrame::new(vb_core::ids::RunId::new(1), StepIdx::ZERO, 1, 1)
        .map_err(|e| TestCaseError::fail(format!("frame: {e:?}")))?;
    Ok(RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: vb_runtime::shard::types::RegisteredExecutionMode::Live,
        frame,
        workflow: wf,
        store: vb_core::value_store::ValueStore::new(),
        action_attempts: vec![0u16; 1].into_boxed_slice(),
        admission: None,
        run_started_millis: None,
        collect_states: vb_runtime::primitives::collect::CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    })
}

proptest! {
    #[test]
    fn ps_006_wait_until_always_requires_timer() {
        let wf = wait_until_wf()?;
        let state = make_state(wf)?;
        prop_assert!(timer_registration_required(&state, StepIdx::ZERO));
    }

    #[test]
    fn ps_006_do_never_requires_timer() {
        let wf = do_wf()?;
        let state = make_state(wf)?;
        prop_assert!(!timer_registration_required(&state, StepIdx::ZERO));
    }

    #[test]
    fn ps_006_missing_step_no_timer(
        step in 50u16..100,
    ) {
        let wf = do_wf()?;
        let state = make_state(wf)?;
        prop_assert!(!timer_registration_required(&state, StepIdx::new(step)));
    }
}
