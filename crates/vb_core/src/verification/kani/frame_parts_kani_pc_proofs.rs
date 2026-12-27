#[kani::proof]
fn set_pc_no_panic() {
    let count: u16 = kani::any();
    let mut current = StepIdx::ZERO;
    let target = StepIdx::new(kani::any());
    let result = assign_pc(&mut current, count, target);
    if target.get() < count {
        assert_eq!(result, Some(()));
        assert_eq!(current, target);
    }
}
#[kani::proof]
// Two states plus loop exit.
#[kani::unwind(3)]
fn checked_pc_assignment() {
    let initial = StepIdx::new(u16::from(kani::any::<bool>()));
    let Ok(mut frame) = RunFrame::new(RunId::new(1), initial, 2, 0) else {
        unreachable!("valid frame dimensions");
    };
    let target = StepIdx::new(kani::any());
    let accepted = target.get() < 2;
    let result = frame.set_pc(target);
    kani::assert(
        if accepted {
            result.is_ok()
        } else {
            matches!(result, Err(CoreError::InvalidProgramCounter { step }) if step == target)
        },
        "PC disposition identifies rejected target",
    );
    kani::assert(
        frame.pc() == if accepted { target } else { initial },
        "PC commit is atomic",
    );
    kani::cover(accepted && initial != target, "PC advances");
    kani::cover(target.get() == 2, "PC exact upper bound refused");
    kani::cover(target.get() == u16::MAX, "PC maximum refused");
    let count: u16 = kani::any();
    let start = StepIdx::new(kani::any());
    let mut position = start;
    let assigned = assign_pc(&mut position, count, target);
    let fits = target.get() < count;
    kani::assert(
        assigned.is_some() == fits,
        "checked PC respects every step count",
    );
    kani::assert(
        position == if fits { target } else { start },
        "checked PC preserves position on every refusal",
    );
    kani::cover(
        count == u16::MAX && target.get() == count - 1 && fits,
        "last representable step commits",
    );
    kani::cover(
        count > 2 && target.get() == count && start.get() < count && !fits,
        "larger frame rejects upper bound",
    );
}

#[kani::proof]
// One state plus loop exit.
#[kani::unwind(2)]
fn execution_charge() {
    let Ok(mut frame) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 0) else {
        unreachable!("valid frame dimensions");
    };
    let before: u64 = kani::any();
    let single: bool = kani::any();
    let cost: u64 = if single { 1 } else { kani::any() };
    frame.executed = before;
    let result = if single {
        frame.increment_executed()
    } else {
        frame.charge_executed(cost)
    };
    let fits = cost <= u64::MAX - before;
    kani::assert(
        if fits {
            result.is_ok()
        } else {
            matches!(result, Err(CoreError::StepCounterOverflow))
        },
        "execution charge exact disposition",
    );
    kani::assert(
        frame.executed() == if fits { before + cost } else { before },
        "execution charge preserves rejected counter",
    );
    kani::cover(single && !fits, "single step overflow");
    kani::cover(!single && !fits, "aggregate overflow");
    kani::cover(
        !single && fits && cost > 1 && frame.executed() == u64::MAX,
        "exact maximum charge",
    );
}

#[kani::proof]
fn set_pc_rejects_out_of_bounds() {
    let count: u16 = kani::any();
    let mut current = StepIdx::ZERO;
    let target = StepIdx::new(kani::any());
    let result = assign_pc(&mut current, count, target);
    if target.get() >= count {
        assert_eq!(result, None);
        assert_eq!(current, StepIdx::ZERO);
    }
}
