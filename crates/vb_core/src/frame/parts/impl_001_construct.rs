fn try_frame_array<T>(len: usize, make: impl FnMut() -> T) -> CoreResult<Box<[T]>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len)
        .map_err(|_| CoreError::AllocationFailed)?;
    if core::mem::size_of::<T>() != 0 && v.capacity() != len {
        return Err(CoreError::AllocationFailed);
    }
    v.resize_with(len, make);
    Ok(v.into_boxed_slice())
}

fn check_shape(shape: dimensions::Shape, first_step: StepIdx) -> CoreResult<()> {
    let reason = match shape {
        dimensions::Shape::Fits => return Ok(()),
        dimensions::Shape::StartOutside => {
            return Err(CoreError::InvalidProgramCounter { step: first_step });
        }
        dimensions::Shape::NoSteps => "step_count_zero",
        dimensions::Shape::OtherSize => "frame_dimension_mismatch",
    };
    Err(CoreError::InvalidCompiledWorkflow { reason })
}

fn validate_frame_dimensions(first_step: StepIdx, step_count: u16) -> CoreResult<usize> {
    check_shape(dimensions::fresh(first_step.get(), step_count), first_step)?;
    Ok(usize::from(step_count))
}

type FrameArrays = (Box<[StepState]>, Box<[crate::value::SlotCell]>);

fn frame_arrays(states_len: usize, slots_len: usize) -> CoreResult<FrameArrays> {
    let states = try_frame_array(states_len, || StepState::Pending)?;
    let cells = try_frame_array(slots_len, crate::value::SlotCell::empty)?;
    Ok((states, cells))
}

impl RunFrame {
    pub fn new(
        run_id: RunId,
        first_step: StepIdx,
        step_count: u16,
        slot_count: u16,
    ) -> CoreResult<Self> {
        let states_len = validate_frame_dimensions(first_step, step_count)?;
        let slots_len = usize::from(slot_count);
        let (states, cells) = frame_arrays(states_len, slots_len)?;
        Ok(Self {
            run_id,
            pc: first_step,
            executed: 0,
            step_count,
            slot_count,
            max_parallel_in_flight: u16::MAX,
            parallel_in_flight: 0,
            states,
            cells,
        })
    }
}

impl RunFrame {
    pub fn reinitialize(
        &mut self,
        run_id: RunId,
        first_step: StepIdx,
        step_count: u16,
        slot_count: u16,
    ) -> CoreResult<()> {
        let shape = dimensions::reuse(
            first_step.get(),
            step_count,
            slot_count,
            self.step_count,
            self.slot_count,
        );
        check_shape(shape, first_step)?;

        self.run_id = run_id;
        self.pc = first_step;
        self.executed = 0;
        self.max_parallel_in_flight = u16::MAX;
        self.parallel_in_flight = 0;
        for state in &mut self.states {
            *state = StepState::Pending;
        }
        for cell in &mut self.cells {
            *cell = crate::value::SlotCell::empty();
        }
        Ok(())
    }
}

#[cfg(test)]
mod allocation_tests {
    use super::*;

    #[test]
    fn frame_zero_length() -> Result<(), Box<dyn std::error::Error>> {
        let arr = try_frame_array(0usize, || 42u8)?;
        let expected: &[u8] = &[];
        check_assert_eq!(arr.as_ref(), expected);
        Ok(())
    }

    #[test]
    fn frame_small_length() -> Result<(), Box<dyn std::error::Error>> {
        let arr = try_frame_array(3usize, || 7u8)?;
        check_assert_eq!(arr.as_ref(), &[7u8, 7, 7]);
        Ok(())
    }

    #[test]
    fn frame_capacity_overflow() {
        let result = try_frame_array(usize::MAX, || 0u8);
        assert!(matches!(result, Err(CoreError::AllocationFailed)));
    }

    #[test]
    fn frame_unit_values() -> Result<(), Box<dyn std::error::Error>> {
        let arr = try_frame_array(3usize, || ())?;
        check_assert_eq!(arr.len(), 3);
        check_assert_eq!(arr.as_ref(), &[(), (), ()]);
        Ok(())
    }
}
