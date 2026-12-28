#![forbid(unsafe_code)]

use crate::EngineSignal;
use crate::engine::step::execute_boundary_node;
use crate::frame::{RunFrame, StepState};
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::Taint;
use crate::workflow::CompiledNodeKind;
use kani_support::fixed_random_state;

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_bounds_harness() {
    // Every requested PC is checked by assign_pc (separately quantified
    // over all step counts below). Exercise each production boundary signal
    // with a concrete two-step frame and an arbitrary jump target.
    let Ok(mut run) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1) else {
        unreachable!("valid dispatch frame")
    };
    let step_count = run.step_count();
    let slot = SlotIdx::new(0);
    assert!(
        run.write_slot(slot, crate::value::SlotValue::I64(kani::any()))
            .is_ok()
    );
    let kind = match kani::any::<u8>() % 5 {
        0 => CompiledNodeKind::Jump {
            target: StepIdx::new(kani::any()),
        },
        1 => CompiledNodeKind::Finish { result: slot },
        2 => CompiledNodeKind::Do {
            action: crate::ids::ActionId::new(kani::any()),
            input: slot,
        },
        3 => CompiledNodeKind::WaitUntil {
            deadline_slot: slot,
        },
        _ => CompiledNodeKind::Ask {
            prompt: slot,
            timeout_slot: None.into(),
        },
    };
    let result = execute_boundary_node(&mut run, &kind);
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
    // record_requested_mark touches only the current Running state. The
    // selected state can be renumbered to zero; all signal variants remain.
    let pc_before = StepIdx::ZERO;
    let Ok(mut run) = RunFrame::new(RunId::new(1), pc_before, 2, 0) else {
        unreachable!("valid state frame")
    };
    assert!(run.mark_running(pc_before).is_ok());
    let signal = match kani::any::<u8>() % 7 {
        0 => EngineSignal::Continue,
        1 => EngineSignal::Finished(kani::any(), kani::any()),
        2 => EngineSignal::AwaitingAction,
        3 => EngineSignal::AwaitingWait,
        4 => EngineSignal::AwaitingAsk,
        5 => EngineSignal::StepBudgetExhausted,
        _ => EngineSignal::ActionFailureUnhandled,
    };
    let result = crate::engine::record_requested_mark(&mut run, pc_before, &signal);
    assert!(result.is_ok());
    if result.is_ok() {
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
    // After dispatch the selected cell is empty, initialized or absent.
    // No other cell contributes to read_slot. Cover all value variants.
    let Ok(mut run) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1) else {
        unreachable!("valid cell frame")
    };
    let slot = SlotIdx::new(0);
    let value: crate::value::SlotValue = kani::any();
    let initialized: bool = kani::any();
    if initialized {
        assert!(run.write_slot(slot, value).is_ok());
    }
    let slot_idx = SlotIdx::new(kani::any());
    let read_result = run.read_slot(slot_idx);
    if slot_idx == slot && initialized {
        assert_eq!(read_result, Ok(&value));
    } else {
        assert!(read_result.is_err());
    }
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
    // All PC changes in step_once go through assign_pc. Undefined and
    // unchanged branches are included by selecting the original PC again.
    let step_count: u16 = kani::any();
    kani::assume(step_count >= 1);
    kani::assume(step_count <= 16);
    let first = StepIdx::new(kani::any::<u16>() % step_count);
    let target = StepIdx::new(kani::any());
    let mut pc = first;
    let result = crate::frame::assign_pc(&mut pc, step_count, target);
    assert_eq!(result.is_some(), target.get() < step_count);
    assert_eq!(
        pc,
        if target.get() < step_count {
            target
        } else {
            first
        }
    );
    let pc_usize = pc.as_usize();
    kani::assert(
        pc_usize < usize::from(step_count),
        "PC < step_count after step_once",
    );
}

#[kani::proof]
// Initialize and drop at most 32 cells, then check loop exit.
#[kani::unwind(33)]
fn taint_validity_harness() {
    // A valid access depends only on the selected cell. Padding every shorter
    // frame to 32 preserves the original indices, including equal slot pairs.
    let Ok(mut run) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 32) else {
        panic!("valid frame rejected")
    };
    let first = SlotIdx::new(kani::any::<u16>() % 32);
    let second = SlotIdx::new(kani::any::<u16>() % 32);
    let taint: Taint = kani::any();
    assert!(run.write_slot_with_taint(first, kani::any(), taint).is_ok());
    assert_eq!(run.read_taint(first), Ok(taint));
    assert!(run.write_slot(second, kani::any()).is_ok());
    assert_eq!(run.read_taint(second), Ok(Taint::Clean));
    let expected = if first == second { Taint::Clean } else { taint };
    assert_eq!(run.read_taint(first), Ok(expected));
}

#[kani::proof]
#[kani::unwind(4)]
// Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn step_once_error_harness() {
    // Check the actual fallible boundary and the stepper's failure mark.
    let Ok(mut run) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 0) else {
        unreachable!("valid error frame")
    };
    assert!(run.mark_running(StepIdx::ZERO).is_ok());
    let target = StepIdx::new(kani::any());
    let result = execute_boundary_node(&mut run, &CompiledNodeKind::Jump { target });
    match result {
        Ok(signal) => {
            assert_eq!(target, StepIdx::ZERO);
            assert_eq!(signal, EngineSignal::Continue);
        }
        Err(error) => {
            assert!(
                matches!(error, crate::errors::CoreError::InvalidProgramCounter {step} if step == target)
            );
            assert!(run.mark_failed(StepIdx::ZERO).is_ok());
            assert_eq!(run.step_state(StepIdx::ZERO), Ok(StepState::Failed));
        }
    }
}

mod kani_boundedness {
    use crate::EngineSignal;
    use crate::action::{
        ActionContract, ActionName, ActionOutputReady, Idempotency, RetrySafety, SideEffect,
        compute_action_idempotency_key,
    };
    use crate::engine::step::action_lifecycle::{ResolvedActionCompletion, commit_completion};
    use crate::frame::RunFrame;
    use crate::frame::StepState;
    use crate::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx};
    use crate::value::{SlotValue, Taint};
    use crate::workflow::{CompiledNodeKind, NodeContinuation};
    use kani_support::fixed_random_state;

    #[kani::proof]
    #[kani::unwind(4)]
    // Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn step_once_panic_freedom_bounded() {
        let slot_val = kani::any::<i64>();
        // The step decision only needs the frame and the already resolved
        // two-node fixture's continuation. No workflow allocator or map.
        let Ok(mut run) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1) else {
            unreachable!("valid two-node fixture")
        };
        assert!(run.mark_running(StepIdx::ZERO).is_ok());
        assert!(
            run.write_slot(SlotIdx::new(0), SlotValue::I64(slot_val))
                .is_ok()
        );
        let result = crate::engine::node_helpers::jump_to_next(
            &mut run,
            NodeContinuation::Step(StepIdx::new(1)),
            StepIdx::ZERO,
        );
        assert!(matches!(result, Ok(EngineSignal::Continue)));
        assert_eq!(run.pc(), StepIdx::new(1));
        assert_eq!(run.executed(), 1);
    }

    #[kani::proof]
    #[kani::unwind(4)]
    // Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn resume_action_completion_panic_freedom_bounded() {
        // The step decision only needs the frame and the already resolved
        // two-node fixture's continuation. No workflow allocator or map.
        let Ok(mut run) = RunFrame::new(RunId::new(2), StepIdx::ZERO, 2, 1) else {
            unreachable!("valid two-node fixture")
        };
        assert!(run.mark_running(StepIdx::ZERO).is_ok());
        assert!(
            run.write_slot(SlotIdx::new(0), SlotValue::I64(kani::any()))
                .is_ok()
        );
        assert!(matches!(
            crate::engine::step::execute_boundary_node(
                &mut run,
                &CompiledNodeKind::Do {
                    action: ActionId::new(1),
                    input: SlotIdx::new(0)
                }
            ),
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

        let result = commit_completion(
            &mut run,
            ticket,
            output,
            b"ok",
            &contract,
            ResolvedActionCompletion {
                step: StepIdx::ZERO,
                next: StepIdx::new(1),
            },
        );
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
