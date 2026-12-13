#![forbid(unsafe_code)]

mod event;

pub use event::TraceEvent;

use std::collections::VecDeque;

use rtrb::RingBuffer;
use vb_core::ids::RunId;

#[derive(Debug)]
pub struct TraceRing {
    producer: rtrb::Producer<TraceEvent>,
    consumer: rtrb::Consumer<TraceEvent>,
    capacity: usize,
    dropped: u64,
    history: VecDeque<TraceEvent>,
}

pub(crate) fn validate_trace_capacity(capacity: usize) -> crate::RuntimeResult<()> {
    let effective = capacity.max(1);
    if effective.checked_mul(2).is_none()
        || std::alloc::Layout::array::<TraceEvent>(effective).is_err()
    {
        return Err(crate::RuntimeError::TraceCapacityOverflow {
            requested: capacity,
        });
    }
    Ok(())
}

impl TraceRing {
    pub fn try_new(capacity: usize) -> crate::RuntimeResult<Self> {
        validate_trace_capacity(capacity)?;
        Ok(Self::new(capacity))
    }

    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let effective = capacity.max(1);
        let (producer, consumer) = RingBuffer::new(effective);
        Self {
            producer,
            consumer,
            capacity: effective,
            dropped: 0,
            history: VecDeque::with_capacity(effective),
        }
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.consumer.slots()
    }

    #[must_use]
    pub fn pending_is_empty(&self) -> bool {
        self.consumer.is_empty()
    }

    pub fn len(&self) -> usize {
        self.pending_len()
    }
    pub fn is_empty(&self) -> bool {
        self.pending_is_empty()
    }

    #[must_use]
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    #[must_use]
    pub fn history_is_empty(&self) -> bool {
        self.history.is_empty()
    }

    pub fn push(&mut self, event: TraceEvent) -> bool {
        let remembered = event.clone();
        if let Ok(()) = self.producer.push(event) {
            self.remember(remembered);
            true
        } else {
            self.dropped = self.dropped.saturating_add(1);
            false
        }
    }

    pub fn drain(&mut self) -> Vec<TraceEvent> {
        let mut events = Vec::with_capacity(self.capacity);
        self.drain_into(self.capacity, &mut events);
        events
    }

    pub fn drain_into(&mut self, limit: usize, events: &mut Vec<TraceEvent>) {
        let mut drained = 0usize;
        while drained < limit {
            let Ok(event) = self.consumer.pop() else {
                return;
            };
            events.push(event);
            drained = match drained.checked_add(1) {
                Some(next) => next,
                None => return,
            };
        }
    }

    pub fn drain_for_run(&mut self, target: RunId, limit: usize) -> Vec<TraceEvent> {
        let bounded_limit = limit.min(self.capacity);
        let mut events = Vec::with_capacity(bounded_limit);
        if bounded_limit == 0 {
            return events;
        }
        let mut preserved = VecDeque::with_capacity(self.capacity);
        let mut inspected = 0usize;
        while inspected < self.capacity {
            let Ok(event) = self.consumer.pop() else {
                break;
            };
            if event.run_id() == target && events.len() < bounded_limit {
                events.push(event);
            } else {
                preserved.push_back(event);
            }
            inspected = match inspected.checked_add(1) {
                Some(next) => next,
                None => break,
            };
        }
        while let Some(event) = preserved.pop_front() {
            if self.producer.push(event).is_err() {
                let remaining = u64::try_from(preserved.len()).unwrap_or(u64::MAX);
                self.dropped = self.dropped.saturating_add(1).saturating_add(remaining);
                break;
            }
        }
        events
    }

    pub fn snapshot_for_run(&self, target: RunId, limit: usize) -> Vec<TraceEvent> {
        let bounded_limit = limit.min(self.capacity);
        let mut events = Vec::with_capacity(bounded_limit);
        let mut inspected = 0usize;
        for event in &self.history {
            if inspected >= bounded_limit {
                return events;
            }
            if event.run_id() == target {
                events.push(event.clone());
                inspected = match inspected.checked_add(1) {
                    Some(next) => next,
                    None => return events,
                };
            }
        }
        events
    }

    #[must_use]
    pub fn has_terminal_event_for_run(&self, target: RunId) -> bool {
        let mut inspected = 0usize;
        for event in &self.history {
            if inspected >= self.capacity {
                return false;
            }
            if event.is_terminal_for_run(target) {
                return true;
            }
            inspected = match inspected.checked_add(1) {
                Some(next) => next,
                None => return false,
            };
        }
        false
    }

    fn remember(&mut self, event: TraceEvent) {
        while self.history.len() >= self.capacity {
            if self.history.pop_front().is_none() {
                return;
            }
        }
        self.history.push_back(event);
    }

    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[cfg(test)]
mod tests;
