#[kani::proof]
fn validate_transition_no_panic_random() {
    let current_u8: u8 = kani::any();
    let new_u8: u8 = kani::any();
    let current = step_state_from_u8(current_u8);
    let new = step_state_from_u8(new_u8);
    assert_eq!(
        validate_transition_inline(current, new),
        crate::kani_step_state_transition::transition_contract(current, new)
    );
}

#[kani::proof]
fn validate_transition_idempotent() {
    let state_u8 = kani::any::<u8>();
    let state = step_state_from_u8(state_u8 % 8);
    let result = validate_transition_inline(state, state);
    kani::assert(result, "self-transition always valid");
}

#[kani::proof]
fn validate_transition_running_to_all_valid_targets() {
    let c = StepState::Running;
    let target: StepState = kani::any();
    let result = validate_transition_inline(c, target);
    if target != StepState::Pending {
        kani::assert(result, "Running can transition to non-Pending state");
    } else {
        kani::assert(!result, "Running cannot transition to Pending");
    }
}

#[kani::proof]
fn validate_transition_terminal_blocks_all() {
    let terminal: StepState = kani::any();
    let target: StepState = kani::any();
    let is_terminal = matches!(
        terminal,
        StepState::Succeeded | StepState::Failed | StepState::Skipped | StepState::Cancelled
    );
    kani::assume(is_terminal);
    let result = validate_transition_inline(terminal, target);
    if terminal == target {
        kani::assert(result, "terminal->self allowed");
    } else if terminal == StepState::Succeeded && target == StepState::Pending {
        kani::assert(result, "Succeeded->Pending allowed by proof kernel");
    } else {
        kani::assert(!result, "terminal->other blocked");
    }
}

#[kani::proof]
// Two states plus exit. InvalidProgramCounter contains only a StepIdx.
#[kani::unwind(3)]
fn set_pc_no_panic() {
    // The frame decision reads only the step count. The matching assign_pc
    // proof exercises all u16 counts without allocating a state vector.
    let step_count = 2;

    let pc_raw: u16 = kani::any();

    let pc = StepIdx::new(pc_raw);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    let result = frame.set_pc(pc);
    if pc_raw < step_count {
        assert!(result.is_ok());
        assert_eq!(frame.pc(), pc);
    } else {
        assert!(
            matches!(result, Err(crate::CoreError::InvalidProgramCounter {step}) if step == pc)
        );
        assert_eq!(frame.pc(), StepIdx::ZERO);
    }
}

#[kani::proof]
fn increment_executed_no_panic() {
    // increment_executed reads only the counter, initially zero for every frame.
    let step_count = 2;

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    assert!(frame.increment_executed().is_ok());
    assert_eq!(frame.executed(), 1);
}

#[kani::proof]
// One state and one slot plus exit. InvalidProgramCounter contains only a StepIdx.
#[kani::unwind(2)]
fn set_pc_rejects_out_of_bounds() {
    // The frame decision reads only the step count. The matching assign_pc
    // proof exercises all u16 counts without allocating a state vector.
    let step_count = 1;

    let pc_raw: u16 = kani::any();

    let pc = StepIdx::new(pc_raw);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    let result = frame.set_pc(pc);
    if pc_raw < step_count {
        assert!(result.is_ok());
        assert_eq!(frame.pc(), pc);
    } else {
        assert!(
            matches!(result, Err(crate::CoreError::InvalidProgramCounter {step}) if step == pc)
        );
        assert_eq!(frame.pc(), StepIdx::ZERO);
    }
}

#[kani::proof]
// Frame initialization visits at most 16 slots plus the loop exit.
#[kani::unwind(17)]
fn read_slot_no_panic() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, slot_count);
    let Ok(frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    assert!(
        matches!(frame.read_slot(slot), Err(crate::errors::CoreError::SlotUninitialized { slot: actual }) if actual == slot)
    );
}

#[kani::proof]
// Frame initialization visits at most 16 slots plus the loop exit.
#[kani::unwind(17)]
fn write_slot_no_panic() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, slot_count);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    let value: SlotValue = kani::any();
    assert!(frame.write_slot(slot, value).is_ok());
    assert!(matches!(frame.read_slot(slot), Ok(actual) if *actual == value));
}

#[kani::proof]
// Frame initialization visits at most 16 slots plus the loop exit.
#[kani::unwind(17)]
fn read_taint_no_panic() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, slot_count);
    let Ok(frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    assert!(
        matches!(frame.read_taint(slot), Err(crate::errors::CoreError::SlotUninitialized { slot: actual }) if actual == slot)
    );
}

#[kani::proof]
// Frame initialization visits at most 16 slots plus the loop exit.
#[kani::unwind(17)]
fn write_taint_no_panic_initialized() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let taint: Taint = kani::any();

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, slot_count);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    let value: SlotValue = kani::any();
    assert!(frame.write_slot(slot, value).is_ok());

    assert!(frame.write_taint(slot, taint).is_ok());
    assert!(matches!(frame.read_taint(slot), Ok(actual) if actual == taint));
}

#[kani::proof]
fn slot_count_edge_cases() {
    // Enumerate both edge lengths so frame allocation has a concrete size.
    let empty = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 0);
    let single = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1);
    kani::assert(
        empty.is_ok() && single.is_ok(),
        "slot_count 0 and 1 are valid",
    );
    std::mem::forget((empty, single));
}

#[kani::proof]
// Frame initialization visits at most 16 slots plus the loop exit.
#[kani::unwind(17)]
fn write_slot_with_taint_atomic() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let value: SlotValue = kani::any();
    let taint: Taint = kani::any();

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, slot_count);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    let result = frame.write_slot_with_taint(slot, value, taint);
    kani::assert(
        result.is_ok(),
        "write_slot_with_taint succeeds for valid slot",
    );
    assert!(matches!(frame.read_slot(slot), Ok(actual) if *actual == value));
    assert!(matches!(frame.read_taint(slot), Ok(actual) if actual == taint));
}

#[kani::proof]
fn executed_starts_at_zero() {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1);
    let Ok(frame) = frame else {
        panic!("valid frame dimensions rejected")
    };
    kani::assert(frame.executed() == 0, "executed counter starts at 0");
}

#[kani::proof]
fn increment_executed_advances() {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    let before = frame.executed();
    let result = frame.increment_executed();
    kani::assert(result.is_ok(), "increment_executed returns Ok");
    kani::assert(frame.executed() == before + 1, "executed increments by 1");
}

#[kani::proof]
fn reinitialize_resets_executed() {
    // The reset assigns its scalar fields before visiting either array.
    // Use the largest fixture for both loops and also exercise an empty cell slice.
    check_reset(16, 16);
    check_reset(1, 0);
}

fn check_reset(step_count: u16, slot_count: u16) {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, slot_count);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    assert!(frame.increment_executed().is_ok());
    assert!(frame.increment_executed().is_ok());

    let new_run_id = RunId::new(2);
    let new_pc = StepIdx::ZERO;

    let result = frame.reinitialize(new_run_id, new_pc, step_count, slot_count);
    kani::assert(result.is_ok(), "reinitialize succeeds with valid params");
    kani::assert(
        frame.executed() == 0,
        "executed reset to 0 after reinitialize",
    );
    kani::assert(
        frame.run_id() == new_run_id,
        "run_id updated after reinitialize",
    );
    kani::assert(frame.pc() == new_pc, "pc updated after reinitialize");
}

#[kani::proof]
// ok_or eagerly matches the 27-byte overflow label in InvariantKind, plus exit.
#[kani::unwind(28)]
fn add_parallel_in_flight_increases() {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    frame.set_max_parallel_in_flight(100);

    let before = frame.parallel_in_flight();
    let delta: u16 = kani::any();
    kani::assume(delta > 0);
    kani::assume(delta <= 100);

    let result = frame.add_parallel_in_flight(delta);
    kani::assert(result.is_ok(), "add_parallel_in_flight returns Ok");
    kani::assert(
        frame.parallel_in_flight() == before + delta,
        "parallel_in_flight increases by delta",
    );
}

#[kani::proof]
// ok_or eagerly matches both InvariantKind labels (up to 28 bytes), plus exit.
#[kani::unwind(29)]
fn sub_parallel_in_flight_decreases() {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1);
    let Ok(mut frame) = frame else {
        panic!("valid frame dimensions rejected")
    };

    frame.set_max_parallel_in_flight(100);
    assert!(frame.add_parallel_in_flight(10).is_ok());

    let before = frame.parallel_in_flight();
    let delta: u16 = kani::any();
    kani::assume(delta > 0);
    kani::assume(delta <= before);

    let result = frame.sub_parallel_in_flight(delta);
    kani::assert(result.is_ok(), "sub_parallel_in_flight returns Ok");
    kani::assert(
        frame.parallel_in_flight() == before - delta,
        "parallel_in_flight decreases by delta",
    );
}
