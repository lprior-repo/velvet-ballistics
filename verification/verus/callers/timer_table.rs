const CALLS: [&str; 5] = [
    "timer_table::comes_before",
    "timer_table::places",
    "timer_table::put",
    "timer_table::take",
    "timer_table::take_unordered",
];

#[path = "crates/vb_runtime/src/shard/fixed_timers.rs"]
mod fixed_timers {
impl AdmittedTimers {
    pub(crate) fn get(&self, run: RunId) -> Option<PendingTimer> {
        let entry = self
            .entries
            .iter()
            .flatten()
            .find(|entry| entry.run == run)?;
        let (_, step) = self
            .steps
            .iter()
            .flatten()
            .find(|(owner, _)| *owner == run)?;
        Some(PendingTimer {
            step: *step,
            kind: entry.kind,
            generation: entry.generation,
            deadline: entry.deadline,
        })
    }

    pub(crate) fn reserve(&self, run: RunId, capacity: usize) -> RuntimeResult<()> {
        if self.get(run).is_some() {
            return Ok(());
        }
        if self.len >= capacity || self.len >= self.entries.len() || self.len >= self.steps.len() {
            return Err(RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        Ok(())
    }

    fn positions(&self, entry: TimerEntry, capacity: usize) -> RuntimeResult<TimerPositions> {
        self.reserve(entry.run, capacity)?;
        let (old, step, len) = self.owned_positions(entry.run)?;
        let new = self
            .entries
            .iter()
            .flatten()
            .filter(|other| {
                other.run != entry.run
                    && timer_table::comes_before(
                        other.deadline.cmp(&entry.deadline),
                        other.run.get(),
                        entry.run.get(),
                    )
            })
            .count();
        Ok(TimerPositions {
            old,
            new,
            step,
            len,
        })
    }

    fn owned_positions(&self, run: RunId) -> RuntimeResult<(usize, usize, usize)> {
        let old = self
            .entries
            .iter()
            .position(|slot| slot.is_some_and(|old| old.run == run));
        let step = self
            .steps
            .iter()
            .position(|slot| slot.is_some_and(|(owner, _)| owner == run));
        timer_table::places(old, step, self.len).ok_or(RuntimeError::InvalidTimerFire)
    }

    pub(crate) fn insert(
        &mut self,
        run: RunId,
        timer: PendingTimer,
        capacity: usize,
    ) -> RuntimeResult<Option<PendingTimer>> {
        let entry = Self::entry(run, timer);
        let positions = self.positions(entry, capacity)?;
        let previous = self.get(run);
        self.commit(entry, timer.step, positions)?;
        Ok(previous)
    }

    fn commit(
        &mut self,
        entry: TimerEntry,
        step: StepIdx,
        positions: TimerPositions,
    ) -> RuntimeResult<()> {
        let metadata = self
            .steps
            .get_mut(positions.step)
            .ok_or(RuntimeError::InvalidTimerFire)?;
        if !timer_table::put(&mut self.entries, positions.old, positions.new, entry) {
            return Err(RuntimeError::InvalidTimerFire);
        }
        *metadata = Some((entry.run, step));
        self.len = positions.len;
        Ok(())
    }

    pub(crate) fn remove(&mut self, run: RunId) -> Option<PendingTimer> {
        let previous = self.get(run)?;
        let entry = self
            .entries
            .iter()
            .position(|slot| slot.is_some_and(|entry| entry.run == run))?;
        let step = self
            .steps
            .iter()
            .position(|slot| slot.is_some_and(|(owner, _)| owner == run))?;
        let len = self.len.checked_sub(1)?;
        if !timer_table::take(&mut self.entries, entry, self.len)
            || !timer_table::take_unordered(&mut self.steps, step, self.len)
        {
            return None;
        }
        self.len = len;
        Some(previous)
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.entries
            .first()
            .copied()
            .flatten()
            .map(|entry| entry.deadline)
    }

    pub(crate) fn due_peek(&self, now: Instant) -> Option<TimerEntry> {
        self.entries
            .first()
            .copied()
            .flatten()
            .filter(|entry| entry.deadline <= now)
    }

}
}
