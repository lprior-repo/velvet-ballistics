const CALLS: [&str; 2] = ["dimensions::fresh", "dimensions::reuse"];

#[path = "crates/vb_core/src/frame/parts/impl_001_construct.rs"]
mod impl_001_construct {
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

}

#[path = "crates/vb_core/src/frame/parts/impl_001_construct.rs"]
mod impl_001_construct {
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
}
