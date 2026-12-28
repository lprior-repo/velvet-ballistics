use super::helpers::timer_fire;
use super::timer_table;
use super::timer_wheel::TimerEntry;
use super::types::PendingTimer;
use crate::{RuntimeError, RuntimeResult};
use std::time::Instant;
use vb_core::ids::{RunId, StepIdx};

pub(crate) struct AdmittedTimers {
    entries: Box<[Option<TimerEntry>]>,
    steps: Box<[Option<(RunId, StepIdx)>]>,
    len: usize,
}

struct TimerPositions {
    old: usize,
    new: usize,
    step: usize,
    len: usize,
}

fn empty_slots<T: Clone>(capacity: usize) -> RuntimeResult<Box<[Option<T>]>> {
    let mut slots = Vec::new();
    slots
        .try_reserve_exact(capacity)
        .map_err(|_| RuntimeError::ActiveRunCapacityExceeded { capacity })?;
    slots.resize(capacity, None);
    Ok(slots.into_boxed_slice())
}

impl AdmittedTimers {
    pub(crate) fn try_new(capacity: usize) -> RuntimeResult<Self> {
        Ok(Self {
            entries: empty_slots(capacity)?,
            steps: empty_slots(capacity)?,
            len: 0,
        })
    }

    #[cfg(kani)]
    pub(crate) fn empty() -> Self {
        Self {
            entries: Box::new([]),
            steps: Box::new([]),
            len: 0,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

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

    pub(crate) fn prepare(
        &self,
        run: RunId,
        timer: PendingTimer,
        capacity: usize,
    ) -> RuntimeResult<()> {
        self.positions(Self::entry(run, timer), capacity)
            .map(|_| ())
    }

    fn entry(run: RunId, timer: PendingTimer) -> TimerEntry {
        TimerEntry {
            run,
            generation: timer.generation,
            deadline: timer.deadline,
            kind: timer.kind,
        }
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

    pub(crate) fn iter(&self) -> impl Iterator<Item = (RunId, PendingTimer)> + '_ {
        self.steps
            .iter()
            .flatten()
            .filter_map(|(run, _)| self.get(*run).map(|timer| (*run, timer)))
    }

    pub(crate) fn highest_generation(&self, manual: &indexmap::IndexMap<RunId, u64>) -> u64 {
        self.entries
            .iter()
            .take(self.len)
            .flatten()
            .filter(|entry| !manual.contains_key(&entry.run))
            .map(|entry| entry.generation)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn clear(&mut self) {
        self.entries.fill(None);
        self.steps.fill(None);
        self.len = 0;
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
            .filter(|entry| timer_fire::is_due(entry.deadline.cmp(&now)))
    }
}

#[cfg(test)]
#[path = "fixed_timers_tests.rs"]
mod tests;
