const CALLS: [&str; 3] = ["tick_rows::may_start_step", "tick_rows::tick_row_limit", "tick_rows::units_within"];

#[path = "crates/vb_runtime/src/engine/drive/loop_step.rs"]
mod loop_step {
fn run_drive_loop(drive: &mut DriveLoopContext<'_>) -> RuntimeEngineResult<RuntimeSignal> {
    loop {
        if !may_start_step(
            drive.evidence.len(),
            drive.evidence.tick_row_limit(),
            ROWS_PER_UNIT,
        ) {
            return Ok(RuntimeSignal::StepBudgetExhausted);
        }
        let Some(step) = begin_drive_step(drive.plan, drive.run, drive.budget, drive.evidence)?
        else {
            return Ok(RuntimeSignal::StepBudgetExhausted);
        };
        let node = step.node;
        let result = drive_one_step(drive, step)?;
        drive
            .budget
            .charge(list_steps(drive.plan, node, drive.store));
        match result {
            DriveStepResult::RecoveredFailure => continue,
            DriveStepResult::Signal(RuntimeSignal::Continue) => {}
            DriveStepResult::Signal(signal) => return Ok(signal),
        }
    }
}

}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_drive_apply.rs"]
mod chunk_005_drive_apply {
impl Shard {
    fn cap_tick_rows(
        &self,
        evidence: &mut EvidenceCollector,
        step_budget_per_tick: u64,
    ) -> RuntimeEngineResult<u64> {
        use crate::engine::drive::loop_step::tick_rows::{
            ROWS_PER_UNIT, TRAILER_ROWS, tick_row_limit, units_within,
        };
        let capacity = evidence.capacity();
        self.require_tick_capacity(capacity)?;
        // An unreadable room is treated as unknown; the batch append then reports the real error.
        let room = self
            .journal
            .batch_room()
            .ok()
            .flatten()
            .unwrap_or(usize::MAX);
        let limit = tick_row_limit(capacity, room, TRAILER_ROWS);
        evidence.limit_tick_rows(limit);
        let units = units_within(limit, ROWS_PER_UNIT);
        Ok(u64::try_from(units).map_or(step_budget_per_tick, |units| {
            step_budget_per_tick.min(units)
        }))
    }

    fn require_tick_capacity(&self, capacity: usize) -> RuntimeEngineResult<()> {
        use crate::engine::drive::loop_step::tick_rows::{
            ROWS_PER_UNIT, TRAILER_ROWS, tick_row_limit,
        };
        let journal_capacity = self.journal.batch_capacity().unwrap_or(usize::MAX);
        let static_limit = tick_row_limit(capacity, journal_capacity, TRAILER_ROWS);
        if static_limit < ROWS_PER_UNIT {
            return Err(crate::engine::types::RuntimeEngineError::Core(
                vb_core::engine::EngineError::EvidenceCapacityExceeded {
                    step: vb_core::ids::StepIdx::ZERO,
                    slot: vb_core::ids::SlotIdx::ZERO,
                    capacity: static_limit,
                    len: 0,
                    required: "one drive unit of evidence rows",
                },
            ));
        }
        Ok(())
    }

}
}
