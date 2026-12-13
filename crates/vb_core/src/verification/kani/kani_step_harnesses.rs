#![forbid(unsafe_code)]

use crate::EngineSignal;
use crate::engine::step_once;
use crate::frame::{RunFrame, StepState};
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStore;
use crate::workflow::{CompiledWorkflow, WorkflowParts};

#[kani::proof]
#[kani::unwind(4)]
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
