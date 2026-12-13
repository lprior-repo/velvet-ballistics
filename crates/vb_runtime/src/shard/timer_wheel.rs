#![forbid(unsafe_code)]

#[cfg(kani)]
use std::collections::BTreeMap as Map;
use std::collections::BTreeMap;
#[cfg(not(kani))]
use std::collections::HashMap as Map;
use std::time::Instant;

use vb_core::ids::RunId;

use super::types::PendingTimerKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerEntry {
    pub run: RunId,
    pub generation: u64,
    pub deadline: Instant,
    pub kind: PendingTimerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerWheelError {
    GenerationExhausted,
}

#[derive(Debug)]
pub struct TimerWheel {
    by_deadline: BTreeMap<Instant, Vec<TimerEntry>>,
    by_run: Map<RunId, TimerEntry>,
    #[cfg(test)]
    prepared_bucket: Option<Instant>,
}

impl TimerWheel {
    #[must_use]
    pub fn new() -> Self {
        Self {
            by_deadline: BTreeMap::new(),
            by_run: Map::new(),
            #[cfg(test)]
            prepared_bucket: None,
        }
    }

    pub fn insert(
        &mut self,
        run: RunId,
        deadline: Instant,
        kind: PendingTimerKind,
    ) -> Result<(), TimerWheelError> {
        let generation = self.next_generation(run)?;
        self.cancel(run);
        let entry = TimerEntry {
            run,
            generation,
            deadline,
            kind,
        };
        self.by_deadline.entry(deadline).or_default().push(entry);
        self.by_run.insert(run, entry);
        Ok(())
    }

    fn next_generation(&self, run: RunId) -> Result<u64, TimerWheelError> {
        match self.by_run.get(&run).copied() {
            Some(entry) => entry
                .generation
                .checked_add(1)
                .ok_or(TimerWheelError::GenerationExhausted),
            None => Ok(1),
        }
    }

    pub fn cancel(&mut self, run: RunId) -> bool {
        let Some(entry) = self.by_run.remove(&run) else {
            return false;
        };
        if let Some(entries) = self.by_deadline.get_mut(&entry.deadline) {
            entries.retain(|e| e.run != run);
            if entries.is_empty() {
                self.by_deadline.remove(&entry.deadline);
            }
        }
        true
    }

    pub fn fire_expired(&mut self, now: Instant) -> Vec<TimerEntry> {
        let expired = self
            .by_deadline
            .range(..=now)
            .fold(0usize, |count, (_, entries)| {
                count.saturating_add(entries.len())
            });
        let mut fired = Vec::with_capacity(expired);
        while let Some(bucket) = self.by_deadline.first_entry() {
            if *bucket.key() > now {
                break;
            }
            for entry in bucket.remove() {
                if self.by_run.get(&entry.run).copied() == Some(entry) {
                    self.by_run.remove(&entry.run);
                }
                fired.push(entry);
            }
        }
        fired
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        self.by_deadline
            .iter()
            .find_map(|(deadline, entries)| (!entries.is_empty()).then_some(*deadline))
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_run.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_run.len()
    }

    #[must_use]
    pub fn get_kind(&self, run: RunId) -> Option<PendingTimerKind> {
        self.by_run.get(&run).map(|entry| entry.kind)
    }

    #[must_use]
    pub fn get_entry(&self, run: RunId) -> Option<TimerEntry> {
        self.by_run.get(&run).copied()
    }
}

impl Default for TimerWheel {
    fn default() -> Self {
        Self::new()
    }
}

#[path = "timer_wheel/reservation.rs"]
#[cfg(test)]
mod reservation;

#[cfg(test)]
#[path = "timer_wheel/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "timer_wheel/reservation_tests.rs"]
mod reservation_tests;

#[cfg(test)]
#[path = "timer_wheel/shared_bucket_tests.rs"]
mod shared_bucket_tests;
