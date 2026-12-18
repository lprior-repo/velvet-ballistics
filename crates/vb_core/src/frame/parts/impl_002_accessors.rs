impl RunFrame {
    #[must_use]
    pub const fn run_id(&self) -> RunId {
        self.run_id
    }

    #[must_use]
    pub const fn pc(&self) -> StepIdx {
        self.pc
    }

    #[must_use]
    pub const fn executed(&self) -> u64 {
        self.executed
    }

    #[must_use]
    pub const fn step_count(&self) -> u16 {
        self.step_count
    }

    #[must_use]
    pub const fn slot_count(&self) -> u16 {
        self.slot_count
    }

    #[must_use]
    pub const fn max_parallel_in_flight(&self) -> u16 {
        self.max_parallel_in_flight
    }

    pub fn set_max_parallel_in_flight(&mut self, limit: u16) {
        self.max_parallel_in_flight = limit;
    }

    #[must_use]
    pub const fn parallel_in_flight(&self) -> u16 {
        self.parallel_in_flight
    }

    pub fn add_parallel_in_flight(&mut self, count: u16) -> CoreResult<()> {
        let requested = self.parallel_in_flight.checked_add(count).ok_or(
            CoreError::InternalInvariantViolation {
                reason: "parallel_in_flight overflow".into(),
            },
        )?;
        if requested > self.max_parallel_in_flight {
            return Err(CoreError::ParallelLimitExceeded {
                limit: self.max_parallel_in_flight,
            });
        }
        self.parallel_in_flight = requested;
        Ok(())
    }

    pub fn sub_parallel_in_flight(&mut self, count: u16) -> CoreResult<()> {
        self.parallel_in_flight = self.parallel_in_flight.checked_sub(count).ok_or(
            CoreError::InternalInvariantViolation {
                reason: "parallel_in_flight underflow".into(),
            },
        )?;
        Ok(())
    }

    pub fn set_pc(&mut self, pc: StepIdx) -> CoreResult<()> {
        let Some(()) = self.set_pc_checked(pc) else {
            return Err(CoreError::InvalidProgramCounter { step: pc });
        };
        Ok(())
    }

    pub(crate) fn set_pc_checked(&mut self, pc: StepIdx) -> Option<()> {
        if pc.as_usize() >= usize::from(self.step_count) {
            return None;
        }
        self.pc = pc;
        Some(())
    }

    pub fn charge_executed(&mut self, steps: u64) -> CoreResult<()> {
        self.executed = self
            .executed
            .checked_add(steps)
            .ok_or(CoreError::StepCounterOverflow)?;
        Ok(())
    }

    pub fn increment_executed(&mut self) -> CoreResult<()> {
        let Some(()) = self.increment_executed_checked() else {
            return Err(CoreError::StepCounterOverflow);
        };
        Ok(())
    }

    pub(crate) fn increment_executed_checked(&mut self) -> Option<()> {
        let executed = self.executed.checked_add(1)?;
        self.executed = executed;
        Some(())
    }
}
