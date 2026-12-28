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

    /// The lanes in flight once this many more have started. Changes nothing.
    pub fn parallel_with(&self, count: u16) -> CoreResult<u16> {
        let limit = self.max_parallel_in_flight;
        match parallel_capacity::enter(self.parallel_in_flight, count, limit) {
            Room::Lanes(lanes) => Ok(lanes),
            Room::OverLimit => Err(CoreError::ParallelLimitExceeded { limit }),
            Room::Overflow => Err(CoreError::InternalInvariantViolation {
                reason: crate::errors::InvariantKind::ParallelInFlightOverflow,
            }),
        }
    }

    pub fn add_parallel_in_flight(&mut self, count: u16) -> CoreResult<()> {
        self.parallel_in_flight = self.parallel_with(count)?;
        Ok(())
    }

    pub fn sub_parallel_in_flight(&mut self, count: u16) -> CoreResult<()> {
        self.parallel_in_flight = parallel_capacity::leave(self.parallel_in_flight, count).ok_or(
            CoreError::InternalInvariantViolation {
                reason: crate::errors::InvariantKind::ParallelInFlightUnderflow,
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
        assign_pc(&mut self.pc, self.step_count, pc)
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

// Replay reads slot data but can mutate only PC and execution charge.
// Keep those borrows disjoint, including the partial commit on overflow.
pub(crate) struct ReplayCursor<'a> {
    pub(crate) pc: &'a mut StepIdx,
    pub(crate) executed: &'a mut u64,
    pub(crate) step_count: u16,
}

impl RunFrame {
    pub(crate) fn replay_view(&mut self) -> (ReplayCursor<'_>, &[SlotCell]) {
        (
            ReplayCursor {
                pc: &mut self.pc,
                executed: &mut self.executed,
                step_count: self.step_count,
            },
            &self.cells,
        )
    }
}
