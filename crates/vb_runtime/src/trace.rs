#![forbid(unsafe_code)]

mod event;
mod selection;

pub use event::TraceEvent;

use std::collections::VecDeque;

use rtrb::RingBuffer;
use vb_core::ids::RunId;

/// A command whose sender was told it was accepted and that was then dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedCommand {
    pub run: RunId,
    pub ticket: Option<u64>,
    pub reason: String,
    /// Commands dropped since the server started, this one included.
    pub total: u64,
}

#[derive(Debug)]
pub struct TraceRing {
    producer: rtrb::Producer<TraceEvent>,
    consumer: rtrb::Consumer<TraceEvent>,
    capacity: usize,
    dropped: u64,
    history: VecDeque<(u64, TraceEvent)>,
    recorded: u64,
    commands_dropped: u64,
    latest_dropped: Option<DroppedCommand>,
    pub(crate) outcomes: crate::queries::OutcomeTable,
    delivery: Option<crate::queries::OutcomeKey>,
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
            recorded: 0,
            commands_dropped: 0,
            latest_dropped: None,
            outcomes: crate::queries::OutcomeTable::new(),
            delivery: None,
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

    /// Records an event. Whether anybody drains the ring does not matter to the
    /// history, which drops its oldest entry; the answer says if the ring took it.
    pub fn push(&mut self, event: TraceEvent) -> bool {
        self.remember(event.clone());
        let queued = self.producer.push(event).is_ok();
        if !queued {
            self.dropped = self.dropped.saturating_add(1);
        }
        queued
    }

    pub(crate) fn record_dropped_command(&mut self, run: RunId, reason: String) {
        self.record_dropped_command_with_ticket(run, None, reason);
    }

    pub(crate) fn record_dropped_command_with_ticket(
        &mut self,
        run: RunId,
        ticket: Option<u64>,
        reason: String,
    ) {
        if let Some(key) = self.delivery.filter(|key| key.run == run) {
            self.outcomes.record(
                key,
                crate::queries::CommandOutcome::Dropped {
                    reason: reason.clone(),
                },
            );
            self.delivery = None;
        }
        self.push(TraceEvent::CommandDropped { run });
        self.commands_dropped = self.commands_dropped.saturating_add(1);
        self.latest_dropped = Some(DroppedCommand {
            run,
            ticket,
            reason,
            total: self.commands_dropped,
        });
    }

    pub(crate) fn begin_delivery(&mut self, run: RunId, ticket: u64) {
        self.delivery = Some(crate::queries::OutcomeKey {
            run,
            ticket: Some(ticket),
        });
    }

    pub(crate) fn finish_delivery(&mut self, success: bool) {
        use crate::queries::CommandOutcome;
        if let Some(key) = self.delivery.take() {
            let outcome = if success {
                CommandOutcome::Applied
            } else {
                CommandOutcome::Unknown
            };
            self.outcomes.record(key, outcome);
        }
    }

    pub(crate) fn take_dropped_command(&mut self) -> Option<DroppedCommand> {
        self.latest_dropped.take()
    }

    /// Events of one run, each with the number it was recorded under.
    #[must_use]
    pub fn numbered(&self, target: RunId) -> Vec<(u64, TraceEvent)> {
        self.history
            .iter()
            .filter(|(_, event)| event.run_id() == target)
            .cloned()
            .collect()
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
        for _ in 0..self.capacity {
            let Ok(event) = self.consumer.pop() else {
                break;
            };
            if selection::should_drain(
                event.run_id().get(),
                target.get(),
                events.len(),
                bounded_limit,
            ) {
                events.push(event);
            } else {
                preserved.push_back(event);
            }
        }
        self.restore_pending(preserved);
        events
    }

    // Requeue in FIFO order without recording these events in history again.
    fn restore_pending(&mut self, mut preserved: VecDeque<TraceEvent>) {
        while let Some(event) = preserved.pop_front() {
            if self.producer.push(event).is_err() {
                let remaining = u64::try_from(preserved.len()).unwrap_or(u64::MAX);
                self.dropped = self.dropped.saturating_add(1).saturating_add(remaining);
                break;
            }
        }
    }

    pub fn snapshot_for_run(&self, target: RunId, limit: usize) -> Vec<TraceEvent> {
        let bounded_limit = limit.min(self.capacity);
        let mut events = Vec::with_capacity(bounded_limit);
        let mut inspected = 0usize;
        for (_, event) in &self.history {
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
        for (_, event) in &self.history {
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
        self.history.push_back((self.recorded, event));
        self.recorded = self.recorded.saturating_add(1);
    }

    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod dropped_model;

#[cfg(test)]
mod pending_model;
