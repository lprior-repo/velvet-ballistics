    #[kani::proof]
    fn set_pc_no_panic() {
        let step_count: u16 = kani::any();
        kani::assume(step_count > 0);

        let pc_raw: u16 = kani::any();
        kani::assume(pc_raw < step_count);
        let pc = StepIdx::new(pc_raw);

        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1);
        kani::assume(frame.is_ok());
        let mut frame = frame.unwrap();

        let result = frame.set_pc(pc);
        kani::assert(result.is_ok() && frame.pc() == pc, "set_pc with valid idx commits");
    }

    #[kani::proof]
    fn checked_pc_assignment() {
        let initial = StepIdx::new(u16::from(kani::any::<bool>()));
        let Ok(mut frame) = RunFrame::new(RunId::new(1), initial, 2, 0) else {
            return;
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
        kani::assert(frame.pc() == if accepted { target } else { initial }, "PC commit is atomic");
        kani::cover(accepted && initial != target, "PC advances");
        kani::cover(target.get() == 2, "PC exact upper bound refused");
        kani::cover(target.get() == u16::MAX, "PC maximum refused");
        let count: u16 = kani::any();
        let start = StepIdx::new(kani::any());
        let mut position = start;
        let assigned = assign_pc(&mut position, count, target);
        let fits = target.get() < count;
        kani::assert(assigned.is_some() == fits, "checked PC respects every step count");
        kani::assert(position == if fits { target } else { start }, "checked PC preserves position on every refusal");
        kani::cover(count == u16::MAX && target.get() == count - 1 && fits, "last representable step commits");
        kani::cover(count > 2 && target.get() == count && start.get() < count && !fits, "larger frame rejects upper bound");
    }

    #[kani::proof]
    fn execution_charge() {
        let Ok(mut frame) = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 0) else {
            return;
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
            if fits { result.is_ok() } else { matches!(result, Err(CoreError::StepCounterOverflow)) },
            "execution charge exact disposition",
        );
        kani::assert(
            frame.executed() == if fits { before + cost } else { before },
            "execution charge preserves rejected counter",
        );
        kani::cover(single && !fits, "single step overflow");
        kani::cover(!single && !fits, "aggregate overflow");
        kani::cover(!single && fits && cost > 1 && frame.executed() == u64::MAX, "exact maximum charge");
    }

    #[kani::proof]
    fn set_pc_rejects_out_of_bounds() {
        let step_count: u16 = kani::any();
        kani::assume(step_count > 0);

        let pc_raw: u16 = kani::any();
        kani::assume(pc_raw >= step_count);
        let pc = StepIdx::new(pc_raw);

        let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1);
        kani::assume(frame.is_ok());
        let mut frame = frame.unwrap();

        let result = frame.set_pc(pc);
        kani::assert(matches!(result, Err(CoreError::InvalidProgramCounter { step }) if step == pc) && frame.pc() == StepIdx::ZERO, "out-of-bounds set_pc preserves PC");
    }

