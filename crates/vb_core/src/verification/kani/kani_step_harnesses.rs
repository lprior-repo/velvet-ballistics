#![forbid(unsafe_code)]

use crate::EngineSignal;
use crate::engine::step_once;
use crate::frame::{RunFrame, StepState};
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStore;
use crate::workflow::{CompiledWorkflow, WorkflowParts};
use kani_support::fixed_random_state;

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_bounds_harness() {
    let parts: WorkflowParts = kani::any();

    let node_count: u8 = kani::any();
    kani::assume(node_count >= 1);
    kani::assume(node_count <= 16);

    let workflow_result = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: parts.semantic_source_identity,
        source_metadata: parts.source_metadata,
        name: parts.name,
        digest: parts.digest,
        nodes: parts.nodes,
        expressions: parts.expressions,
        accessors: parts.accessors,
        constants: parts.constants,
        slot_count: parts.slot_count,
        symbols_count: parts.symbols_count,
        entry: parts.entry,
        resource_contract: parts.resource_contract,
        step_names: parts.step_names,
        input_slots: parts.input_slots,
    });

    let plan = match workflow_result {
        Ok(w) => w,
        Err(_) => {
            return;
        }
    };

    let step_count = plan.node_count();
    kani::assume(step_count >= 1);
    kani::assume(step_count <= 16);

    let slot_count = plan.slot_count();
    kani::assume(slot_count <= 32);

    let first_step_raw = kani::any::<u16>();
    let first_step = StepIdx::new(first_step_raw % step_count);

    let mut run = match RunFrame::new(RunId::new(1), first_step, step_count, slot_count) {
        Ok(f) => f,
        Err(_) => {
            return;
        }
    };

    let mut store = ValueStore::new();

    let result = step_once(&plan, &mut run, &mut store);

    let pc = run.pc();
    let pc_usize = pc.as_usize();
    kani::assert(
        pc_usize < usize::from(step_count),
        "PC in bounds after step_once",
    );

    match &result {
        Ok(signal) => {
            kani::cover!(
                matches!(signal, EngineSignal::Continue),
                "Continue reachable"
            );
            kani::cover!(
                matches!(signal, EngineSignal::Finished(_, _)),
                "Finished reachable"
            );
            kani::assert(
                !matches!(signal, EngineSignal::StepBudgetExhausted),
                "step_once does not emit StepBudgetExhausted",
            );
            kani::cover!(
                matches!(signal, EngineSignal::AwaitingAction),
                "AwaitingAction reachable"
            );
            kani::cover!(
                matches!(signal, EngineSignal::AwaitingWait),
                "AwaitingWait reachable"
            );
            kani::cover!(
                matches!(signal, EngineSignal::AwaitingAsk),
                "AwaitingAsk reachable"
            );
        }
        Err(_) => {
            kani::cover!(true, "Err path reachable");
        }
    }
}

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_state_mapping_harness() {
    let parts: WorkflowParts = kani::any();
    let workflow_result = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: parts.semantic_source_identity,
        source_metadata: parts.source_metadata,
        name: parts.name,
        digest: parts.digest,
        nodes: parts.nodes,
        expressions: parts.expressions,
        accessors: parts.accessors,
        constants: parts.constants,
        slot_count: parts.slot_count,
        symbols_count: parts.symbols_count,
        entry: parts.entry,
        resource_contract: parts.resource_contract,
        step_names: parts.step_names,
        input_slots: parts.input_slots,
    });

    let plan = match workflow_result {
        Ok(w) => w,
        Err(_) => return,
    };

    let step_count = plan.node_count();
    kani::assume(step_count >= 2);
    kani::assume(step_count <= 16);
    let slot_count = plan.slot_count();
    kani::assume(slot_count <= 32);

    let first_step = StepIdx::new(kani::any::<u16>() % step_count);
    let mut run = match RunFrame::new(RunId::new(1), first_step, step_count, slot_count) {
        Ok(f) => f,
        Err(_) => return,
    };

    let mut store = ValueStore::new();
    let pc_before = run.pc();

    let result = step_once(&plan, &mut run, &mut store);

    if let Ok(signal) = result {
        let state = run.step_state(pc_before);
        kani::assert(state.is_ok(), "step_state read does not panic");

        let expected_state = match signal {
            EngineSignal::Continue | EngineSignal::Finished(_, _) => StepState::Succeeded,
            EngineSignal::AwaitingAction => StepState::Running,
            EngineSignal::StepBudgetExhausted => StepState::Running,
            EngineSignal::ActionFailureUnhandled => StepState::Failed,
            EngineSignal::AwaitingWait => StepState::Waiting,
            EngineSignal::AwaitingAsk => StepState::Asking,
        };

        kani::assert(
            state == Ok(expected_state),
            "states[step] matches signal mapping",
        );
    }
}

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_slot_init_harness() {
    let parts: WorkflowParts = kani::any();
    let workflow_result = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: parts.semantic_source_identity,
        source_metadata: parts.source_metadata,
        name: parts.name,
        digest: parts.digest,
        nodes: parts.nodes,
        expressions: parts.expressions,
        accessors: parts.accessors,
        constants: parts.constants,
        slot_count: parts.slot_count,
        symbols_count: parts.symbols_count,
        entry: parts.entry,
        resource_contract: parts.resource_contract,
        step_names: parts.step_names,
        input_slots: parts.input_slots,
    });

    let plan = match workflow_result {
        Ok(w) => w,
        Err(_) => return,
    };

    let step_count = plan.node_count();
    kani::assume(step_count >= 1);
    kani::assume(step_count <= 16);

    let slot_count = plan.slot_count();
    kani::assume(slot_count <= 32);

    let first_step = StepIdx::new(kani::any::<u16>() % step_count);
    let mut run = match RunFrame::new(RunId::new(1), first_step, step_count, slot_count) {
        Ok(f) => f,
        Err(_) => return,
    };

    let mut store = ValueStore::new();

    let _result = step_once(&plan, &mut run, &mut store);

    let slot_idx = SlotIdx::new(kani::any::<u16>() % slot_count.max(1));
    let read_result = run.read_slot(slot_idx);
    kani::assert(
        read_result.is_err() || read_result.is_ok(),
        "read_slot returns Result (not panic)",
    );
}

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_pc_bounds_harness() {
    let parts: WorkflowParts = kani::any();
    let workflow_result = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: parts.semantic_source_identity,
        source_metadata: parts.source_metadata,
        name: parts.name,
        digest: parts.digest,
        nodes: parts.nodes,
        expressions: parts.expressions,
        accessors: parts.accessors,
        constants: parts.constants,
        slot_count: parts.slot_count,
        symbols_count: parts.symbols_count,
        entry: parts.entry,
        resource_contract: parts.resource_contract,
        step_names: parts.step_names,
        input_slots: parts.input_slots,
    });

    let plan = match workflow_result {
        Ok(w) => w,
        Err(_) => return,
    };

    let step_count = plan.node_count();
    kani::assume(step_count >= 1);
    kani::assume(step_count <= 16);

    let slot_count = plan.slot_count();
    kani::assume(slot_count <= 32);

    let first_step = StepIdx::new(kani::any::<u16>() % step_count);
    let mut run = match RunFrame::new(RunId::new(1), first_step, step_count, slot_count) {
        Ok(f) => f,
        Err(_) => return,
    };

    let mut store = ValueStore::new();

    let _result = step_once(&plan, &mut run, &mut store);

    let pc = run.pc();
    let pc_usize = pc.as_usize();
    kani::assert(
        pc_usize < usize::from(step_count),
        "PC < step_count after step_once",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn taint_validity_harness() {
    let slot_count: u16 = kani::any();
    kani::assume(slot_count <= 32);
    let effective_slot_count = if slot_count == 0 { 1 } else { slot_count };

    let mut run: RunFrame =
        match RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, effective_slot_count) {
            Ok(f) => f,
            Err(_) => return,
        };

    let slot_idx = SlotIdx::new(kani::any::<u16>() % effective_slot_count);
    let value: SlotValue = kani::any();
    kani::assume(matches!(
        value,
        SlotValue::Null
            | SlotValue::Bool(_)
            | SlotValue::I64(_)
            | SlotValue::F64(_)
            | SlotValue::Symbol(_)
    ));
    let taint: Taint = kani::any();

    let write_result = run.write_slot_with_taint(slot_idx, value, taint);

    if write_result.is_ok() {
        let taint_read = run.read_taint(slot_idx);
        kani::assert(taint_read.is_ok(), "taint read does not panic");

        if let Ok(t) = taint_read {
            match t {
                Taint::Clean
                | Taint::DerivedFromSecret
                | Taint::Secret
                | Taint::Random
                | Taint::TimeDependent => {}
            }
        }
    }

    let slot_idx2 = SlotIdx::new(kani::any::<u16>() % effective_slot_count.max(1));
    let value2: SlotValue = kani::any();
    kani::assume(matches!(
        value2,
        SlotValue::Null
            | SlotValue::Bool(_)
            | SlotValue::I64(_)
            | SlotValue::F64(_)
            | SlotValue::Symbol(_)
    ));
    let write_slot_result = run.write_slot(slot_idx2, value2);
    kani::assert(
        write_slot_result.is_ok(),
        "write_slot within effective slot count succeeds",
    );
    let taint_after_write_slot = run.read_taint(slot_idx2);
    kani::assert(
        taint_after_write_slot.is_ok(),
        "read_taint after write_slot does not panic",
    );
}

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_error_harness() {
    let parts: WorkflowParts = kani::any();
    let workflow_result = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: parts.semantic_source_identity,
        source_metadata: parts.source_metadata,
        name: parts.name,
        digest: parts.digest,
        nodes: parts.nodes,
        expressions: parts.expressions,
        accessors: parts.accessors,
        constants: parts.constants,
        slot_count: parts.slot_count,
        symbols_count: parts.symbols_count,
        entry: parts.entry,
        resource_contract: parts.resource_contract,
        step_names: parts.step_names,
        input_slots: parts.input_slots,
    });

    let plan = match workflow_result {
        Ok(w) => w,
        Err(_) => return,
    };

    let step_count = plan.node_count();
    kani::assume(step_count >= 1);
    kani::assume(step_count <= 16);

    let slot_count = plan.slot_count();
    kani::assume(slot_count <= 32);

    let first_step_raw = kani::any::<u16>();
    let first_step = StepIdx::new(first_step_raw % step_count.max(1));

    let mut run = match RunFrame::new(RunId::new(1), first_step, step_count, slot_count) {
        Ok(f) => f,
        Err(_) => return,
    };

    let mut store = ValueStore::new();

    let result = step_once(&plan, &mut run, &mut store);

    match result {
        Ok(_) => {}
        Err(_) => {}
    }
}

mod kani_boundedness {
    use crate::EngineSignal;
    use crate::action::{
        ActionContract, ActionName, ActionOutputReady, Idempotency, RetrySafety, SideEffect,
        compute_action_idempotency_key,
    };
    use crate::engine::{new_run_frame, resume_action_completion, step_once};
    use crate::frame::StepState;
    use crate::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
    use crate::value::{ConstValue, SlotValue, Taint};
    use crate::value_store::ValueStore;
    use crate::workflow::{CompiledNodeKind, CompiledWorkflow, WorkflowParts, node};
    use kani_support::fixed_random_state;

    #[kani::proof]
    #[kani::unwind(4)]
    // Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn step_once_panic_freedom_bounded() {
        let slot_val = kani::any::<i64>();
        let plan = match CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([crate::workflow::CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: crate::workflow::InputSlotKind::Any,
                constraint: crate::workflow::CompiledInputConstraint::required(),
            }]),
            name: Box::<str>::from("kani_nop_finish"),
            digest: WorkflowDigest::from_bytes([0x10; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    None,
                    None,
                ),
            ]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: vec![ConstValue::I64(slot_val)].into_boxed_slice(),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: crate::ResourceContract::DEFAULT,
            step_names: Box::new([]),
        }) {
            Ok(w) => w,
            Err(_) => unreachable!("valid two-node fixture"),
        };

        let mut run = match new_run_frame(RunId::new(1), &plan) {
            Ok(r) => r,
            Err(_) => unreachable!("valid two-node fixture"),
        };
        assert!(
            run.write_slot(SlotIdx::new(0), SlotValue::I64(slot_val))
                .is_ok()
        );
        let mut store = ValueStore::new();

        let result = step_once(&plan, &mut run, &mut store);
        assert!(matches!(result, Ok(EngineSignal::Continue)));
        assert_eq!(run.pc(), StepIdx::new(1));
        assert_eq!(run.executed(), 1);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    // Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn resume_action_completion_panic_freedom_bounded() {
        let plan = match CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([crate::workflow::CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: crate::workflow::InputSlotKind::Any,
                constraint: crate::workflow::CompiledInputConstraint::required(),
            }]),
            name: Box::<str>::from("kani_resume"),
            digest: WorkflowDigest::from_bytes([0x20; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Do {
                        action: ActionId::new(1),
                        input: SlotIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    None,
                    None,
                ),
            ]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: crate::ResourceContract::DEFAULT,
            step_names: Box::new([]),
        }) {
            Ok(w) => w,
            Err(_) => unreachable!("valid two-node fixture"),
        };

        let mut run = match new_run_frame(RunId::new(2), &plan) {
            Ok(r) => r,
            Err(_) => unreachable!("valid two-node fixture"),
        };
        let mut store = ValueStore::new();

        assert!(
            run.write_slot(SlotIdx::new(0), SlotValue::I64(kani::any()))
                .is_ok()
        );
        assert!(matches!(
            step_once(&plan, &mut run, &mut store),
            Ok(EngineSignal::AwaitingAction)
        ));

        let run_id = RunId::new(2);
        let seq = SeqNo::new(1);
        let action = ActionId::new(1);
        let ticket = crate::action::ActionTicket {
            run: run_id,
            step: StepIdx::new(0),
            seq,
            action,
            run_attempt: 1,
            attempt: 1,
            fencing_token: kani::any(),
            idempotency_key: compute_action_idempotency_key(run_id, 1, seq, action),
            capacity: 1,
        };
        let output = ActionOutputReady {
            output_slot: SlotIdx::new(0),
            value: SlotValue::I64(0),
            taint: Taint::Clean,
            encoded_len: 2,
        };
        let contract = ActionContract {
            id: action,
            name: ActionName::from_static_infallible("kani-action"),
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 16,
            max_output_bytes: 16,
            timeout_ms: 1_000,
            idempotency: Idempotency::DeterministicPure,
            side_effect: SideEffect::None,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([]),
        };

        let result = resume_action_completion(&plan, &mut run, ticket, output, b"ok", &contract);
        assert!(matches!(result, Ok((EngineSignal::Continue, _))));
        assert_eq!(run.pc(), StepIdx::new(1));
        assert!(matches!(
            run.read_slot(SlotIdx::new(0)),
            Ok(SlotValue::I64(0))
        ));
    }

    #[kani::proof]
    fn step_state_transition_predicate_never_panics() {
        let current: StepState = kani::any();
        let next: StepState = kani::any();

        let result = crate::frame::is_valid_step_state_transition(current, next);
        assert_eq!(
            result,
            crate::kani_step_state_transition::transition_contract(current, next)
        );
    }
}
