use super::{execute_boundary_node, record_requested_mark};
use crate::EngineSignal;
use crate::errors::EngineError;
use crate::frame::{RunFrame, StepState};
use crate::ids::{ActionId, RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};
use crate::workflow::CompiledNodeKind;

// Check dispatch before workflow validation can filter out invalid destinations.
fn check_boundary(case: u8, raw: u16, value: i64) {
    let start = StepIdx::ZERO;
    let Ok(mut run) = RunFrame::new(RunId::new(1), start, 2, 1) else {
        panic!("two-step fixture rejected");
    };
    let slot = SlotIdx::ZERO;
    let value = SlotValue::I64(value);
    assert!(
        run.write_slot_with_taint(slot, value, Taint::Secret)
            .is_ok()
    );
    assert!(run.mark_running(start).is_ok());
    let target = StepIdx::new(raw);
    let (kind, expected) = match case {
        0 => (CompiledNodeKind::Jump { target }, EngineSignal::Continue),
        1 => (
            CompiledNodeKind::Finish { result: slot },
            EngineSignal::Finished(value, Taint::Secret),
        ),
        2 => (
            CompiledNodeKind::Do {
                action: ActionId::new(raw),
                input: slot,
            },
            EngineSignal::AwaitingAction,
        ),
        3 => (
            CompiledNodeKind::WaitUntil {
                deadline_slot: slot,
            },
            EngineSignal::AwaitingWait,
        ),
        _ => (
            CompiledNodeKind::Ask {
                prompt: slot,
                timeout_slot: None.into(),
            },
            EngineSignal::AwaitingAsk,
        ),
    };
    let result = execute_boundary_node(&mut run, &kind);
    if case == 0 && raw >= 2 {
        assert!(
            matches!(result, Err(EngineError::InvalidProgramCounter { step }) if step == target)
        );
        assert_eq!(run.pc(), start);
        assert_eq!(run.executed(), 0);
        assert!(run.mark_failed(start).is_ok());
        assert_eq!(run.step_state(start), Ok(StepState::Failed));
    } else {
        assert_eq!(result, Ok(expected));
        assert_eq!(run.pc(), if case == 0 { target } else { start });
        assert_eq!(run.executed(), u64::from(case <= 1));
    }
}

fn check_mark(case: u8, value: SlotValue, taint: Taint) {
    let (signal, expected) = match case {
        0 => (EngineSignal::Continue, StepState::Succeeded),
        1 => (EngineSignal::Finished(value, taint), StepState::Succeeded),
        2 => (EngineSignal::AwaitingAction, StepState::Running),
        3 => (EngineSignal::AwaitingWait, StepState::Waiting),
        4 => (EngineSignal::AwaitingAsk, StepState::Asking),
        5 => (EngineSignal::StepBudgetExhausted, StepState::Running),
        _ => (EngineSignal::ActionFailureUnhandled, StepState::Failed),
    };
    let step = StepIdx::ZERO;
    let Ok(mut run) = RunFrame::new(RunId::new(1), step, 2, 0) else {
        panic!("two-step fixture rejected");
    };
    assert!(run.mark_running(step).is_ok());
    assert!(record_requested_mark(&mut run, step, &signal).is_ok());
    assert_eq!(run.step_state(step), Ok(expected));
    assert_eq!(run.step_state(StepIdx::new(1)), Ok(StepState::Pending));
}

#[test]
fn dispatch_and_signal_marks_cover_the_boundary_matrix() {
    for case in 0..5 {
        for raw in [0, 1, 2, u16::MAX] {
            check_boundary(case, raw, i64::MIN);
        }
    }
    for case in 0..7 {
        check_mark(case, SlotValue::Null, Taint::Clean);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn dispatch_preserves_checked_jump_and_signal_contracts() {
    let case = kani::any::<u8>() % 5;
    let target = kani::any();
    check_boundary(case, target, kani::any());
    kani::cover!(case == 0 && target == 1, "jump advances");
    kani::cover!(case == 0 && target == 2, "first invalid target");
    kani::cover!(case == 1, "finish with secret output");
    kani::cover!(case == 2, "do");
    kani::cover!(case == 3, "wait");
    kani::cover!(case == 4, "ask");
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn every_signal_marks_only_the_running_step() {
    let case = kani::any::<u8>() % 7;
    check_mark(case, kani::any(), kani::any());
    kani::cover!(case == 5, "exhaustion leaves running state");
    kani::cover!(case == 6, "unhandled action marks failed");
}

fn check_slot(raw: u16, initialized: bool, value: SlotValue, first: Taint, second: Taint) {
    let Ok(mut run) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1) else {
        panic!("single-slot fixture rejected");
    };
    let slot = SlotIdx::new(raw);
    if initialized {
        assert!(
            run.write_slot_with_taint(SlotIdx::ZERO, value, first)
                .is_ok()
        );
    }
    if raw != 0 {
        assert_eq!(
            run.read_slot(slot),
            Err(EngineError::SlotOutOfBounds { slot })
        );
    } else if !initialized {
        assert_eq!(
            run.read_slot(slot),
            Err(EngineError::SlotUninitialized { slot })
        );
    } else {
        assert_eq!(run.read_taint(slot), Ok(first));
        assert!(run.write_taint(slot, second).is_ok());
        assert_eq!(run.read_taint(slot), Ok(second));
        assert_eq!(run.read_slot(slot), Ok(&value));
    }
}

#[test]
fn slot_read_distinguishes_absence_from_empty_and_replaces_old_taint() {
    for raw in [0, 1, u16::MAX] {
        for initialized in [false, true] {
            check_slot(
                raw,
                initialized,
                SlotValue::I64(9),
                Taint::Secret,
                Taint::Clean,
            );
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn slot_read_and_rewrite_have_exact_dispositions() {
    let raw = kani::any();
    let initialized = kani::any();
    let first = kani::any();
    let second = kani::any();
    check_slot(raw, initialized, kani::any(), first, second);
    kani::cover!(raw == 0 && !initialized, "empty cell");
    kani::cover!(raw == 1, "missing cell");
    kani::cover!(
        raw == 0 && initialized && first == Taint::Secret && second == Taint::Clean,
        "overwrite, not join"
    );
}
