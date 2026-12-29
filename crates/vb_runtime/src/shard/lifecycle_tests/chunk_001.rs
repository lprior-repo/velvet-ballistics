use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, ActionTicket, RetryPolicy as VbRetryPolicy,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::ActionId;
use vb_core::ids::{ConstIdx, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{
    CompiledInputConstraint, CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts,
};

use crate::RuntimeError;
use crate::journal::{RuntimeJournalEvent, SharedRuntimeJournal};
use crate::trace::TraceEvent;

use super::super::types::{
    AskAnswer, AskTicket, InspectResponse, PendingTimerKind, Shard, ShardCommand, ShardConfig,
};

fn timer_command(
    shard: &Shard,
    run: RunId,
) -> Result<ShardCommand, proptest::test_runner::TestCaseError> {
    let Some(entry) = shard.timer_entry(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timer_command requires a live captured timer entry",
        ));
    };
    std::thread::sleep(
        entry
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    Ok(ShardCommand::TimerFired {
        run: entry.run,
        generation: entry.generation,
        deadline: entry.deadline,
        kind: entry.kind,
    })
}

fn invalid_timer_command(run: RunId) -> ShardCommand {
    ShardCommand::TimerFired {
        run,
        generation: 0,
        deadline: std::time::Instant::now(),
        kind: PendingTimerKind::Wait,
    }
}

#[test]
fn suspended_trace_fixture_requires_continuation_and_output() -> Result<(), &'static str> {
    crate::shard::tests::test_fixtures::check_suspended_trace_fixture(suspended_workflow())
}

fn suspended_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(vb_core::ids::StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("suspended"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn zero_retry_policy_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_policy = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(2)),
    );
    let retry = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(1),
            body: StepIdx::new(1),
            exhausted: StepIdx::new(3),
        },
        None,
        None,
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("zero_retry_policy"),
        digest: WorkflowDigest::from_bytes([8; 32]),
        nodes: Box::from([set_policy, action, retry, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(0)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

pub(super) fn finished_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_const = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finished"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn error_handler_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let guard = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(1),
            handler: StepIdx::new(2),
            error_slot: None.into(),
        },
        None,
        None,
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(3)),
    );
    let handler = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(3)),
    );
    let finish_node = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("error_handler"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        nodes: Box::from([guard, action, handler, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(false)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn wait_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_deadline = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let wait = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        Some(StepIdx::new(2)),
    );
    let finish_node = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("wait_then_finish"),
        digest: WorkflowDigest::from_bytes([4; 32]),
        nodes: Box::from([set_deadline, wait, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[cfg(test)]
mod vb_3l40a_contract_validation_tests {
    use super::*;
    use crate::RuntimeError;
    use crate::shard::Shard;
    use crate::shard::ShardConfig;
    use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, WorkflowParts};

    fn do_workflow() -> Result<CompiledWorkflow, proptest::test_runner::TestCaseError> {
        let node = vb_core::workflow::node(
            vb_core::ids::StepIdx::ZERO,
            CompiledNodeKind::Do {
                action: vb_core::ids::ActionId::new(0),
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        );
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: Box::from("test-do"),
            digest: vb_core::ids::WorkflowDigest::from_bytes([3u8; 32]),
            nodes: Box::from([node, contract_finish(StepIdx::new(1), SlotIdx::ZERO)]),
            expressions: Box::from([]),
            accessors: Box::from([]),
            constants: Box::from([]),
            slot_count: 1,
            symbols_count: 0,
            entry: vb_core::ids::StepIdx::ZERO,
            step_names: Box::from([]),
            resource_contract: ResourceContract::DEFAULT,
            input_slots: Box::from([vb_core::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(0),
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            }]),
        };
        Ok(CompiledWorkflow::try_from_parts(parts)?)
    }

    fn make_contract(
        id: vb_core::ids::ActionId,
        name: &str,
        required_caps: Box<[vb_core::capability::Capability]>,
    ) -> Result<vb_core::action::ActionContract, proptest::test_runner::TestCaseError> {
        Ok(vb_core::action::ActionContract {
            id,
            name: vb_core::action::ActionName::new(name)?,
            input_slot_count: 0,
            output_slot_count: 0,
            max_input_bytes: 0,
            max_output_bytes: 0,
            timeout_ms: 1000,
            idempotency: vb_core::action::Idempotency::DeterministicPure,
            side_effect: vb_core::action::SideEffect::None,
            retry_safety: vb_core::action::RetrySafety::Safe,
            required_capabilities: required_caps,
        })
    }

    #[test]
    fn validate_rejects_insufficient_capability() -> proptest::test_runner::TestCaseResult {
        let shard_config = ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let shard = Shard::new(shard_config)?;
        let run = vb_core::ids::RunId::new(1);
        let workflow = do_workflow()?;

        let cap =
            vb_core::capability::Capability::new("storage".into(), vb_core::ids::ActionId::new(0));
        let contract = make_contract(
            vb_core::ids::ActionId::new(0),
            "test",
            Box::new([cap.clone()]),
        )?;

        let granted = vb_core::capability::CapabilitySet::from_grants(Box::new([
            vb_core::capability::Capability::new("other".into(), vb_core::ids::ActionId::new(0)),
        ]));

        let result =
            shard.validate_submit_admission_with_contracts(run, &workflow, granted, &[contract]);

        match result {
            Err(RuntimeError::AdmissionCapabilityDenied { required, .. }) => {
                proptest::prop_assert_eq!(&required, &cap);
                proptest::prop_assert_eq!(required.name(), "storage");
            }
            other => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected AdmissionCapabilityDenied, got: {other:?}"
                )));
            }
        }
        Ok(())
    }

    #[test]
    fn validate_accepts_sufficient_capability() -> proptest::test_runner::TestCaseResult {
        let shard_config = ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 8,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let shard = Shard::new(shard_config)?;
        let run = vb_core::ids::RunId::new(2);
        let workflow = do_workflow()?;

        let cap =
            vb_core::capability::Capability::new("storage".into(), vb_core::ids::ActionId::new(0));
        let contract = make_contract(
            vb_core::ids::ActionId::new(0),
            "test",
            Box::new([cap.clone()]),
        )?;

        let granted = vb_core::capability::CapabilitySet::from_grants(Box::new([cap.clone()]));

        let result =
            shard.validate_submit_admission_with_contracts(run, &workflow, granted, &[contract]);

        proptest::prop_assert_eq!(result, Ok(()));
        Ok(())
    }
}
