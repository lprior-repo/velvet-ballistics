#![forbid(unsafe_code)]

use std::collections::VecDeque;
#[cfg(kani)]
use std::collections::{BTreeMap as Map, BTreeSet as Set};
#[cfg(not(kani))]
use std::collections::{HashMap as Map, HashSet as Set};

use vb_core::action::{ActionError, ActionTicket, Idempotency};

const DEFAULT_CAPACITY: usize = 1024;

#[derive(Debug, Clone)]
pub struct IdempotencyTracker {
    completed: Map<u128, ActionTicket>,
    order: VecDeque<u128>,
    capacity: usize,
    at_least_once_completed: Set<u128>,
    at_least_once_order: VecDeque<u128>,
}

impl IdempotencyTracker {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self::with_capacity(capacity)
    }

    #[must_use]
    pub fn with_default_capacity() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let effective_capacity = capacity.max(1);
        Self {
            completed: Map::new(),
            order: VecDeque::new(),
            capacity: effective_capacity,
            at_least_once_completed: Set::new(),
            at_least_once_order: VecDeque::new(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.completed.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.completed.len()
    }

    #[must_use]
    pub fn mark_dispatched(&self, ticket: &ActionTicket) -> bool {
        !self.completed.contains_key(&ticket.idempotency_key)
    }

    pub fn mark_completed(&mut self, ticket: &ActionTicket) -> Result<(), ActionError> {
        if self.completed.contains_key(&ticket.idempotency_key) {
            return Err(ActionError::CompletionAlreadyRecorded);
        }
        self.evict_if_full();
        self.completed.insert(ticket.idempotency_key, *ticket);
        self.order.push_back(ticket.idempotency_key);
        Ok(())
    }

    pub fn mark_completed_for_policy(
        &mut self,
        policy: Idempotency,
        key: u128,
    ) -> Result<(), ActionError> {
        match policy {
            Idempotency::DeterministicPure | Idempotency::IdempotentExternal => Ok(()),
            Idempotency::AtLeastOnceExternal => self
                .record_at_least_once(key)
                .then_some(())
                .ok_or(ActionError::CompletionAlreadyRecorded),
            _ => Err(ActionError::NonIdempotentReplayBlocked),
        }
    }

    #[must_use]
    pub fn is_completed(&self, ticket: &ActionTicket) -> bool {
        self.completed.contains_key(&ticket.idempotency_key)
    }

    #[must_use]
    pub fn is_duplicate_completion(&self, ticket: &ActionTicket) -> bool {
        self.completed.contains_key(&ticket.idempotency_key)
    }

    #[must_use]
    pub fn track_for_policy(&mut self, policy: Idempotency, key: u128) -> bool {
        match policy {
            Idempotency::DeterministicPure | Idempotency::IdempotentExternal => true,
            Idempotency::AtLeastOnceExternal => self.record_at_least_once(key),
            _ => false,
        }
    }

    #[must_use]
    pub fn is_completed_for_policy(&self, policy: Idempotency, key: u128) -> bool {
        match policy {
            Idempotency::DeterministicPure | Idempotency::IdempotentExternal => false,
            Idempotency::AtLeastOnceExternal => self.at_least_once_completed.contains(&key),
            _ => false,
        }
    }

    fn record_at_least_once(&mut self, key: u128) -> bool {
        if self.at_least_once_completed.contains(&key) {
            return false;
        }
        if self.at_least_once_order.len() == self.capacity
            && let Some(oldest) = self.at_least_once_order.pop_front()
        {
            self.at_least_once_completed.remove(&oldest);
        }
        self.at_least_once_order.push_back(key);
        self.at_least_once_completed.insert(key)
    }

    fn evict_if_full(&mut self) {
        if self.completed.len() < self.capacity {
            return;
        }
        if let Some(key) = self.order.pop_front() {
            self.completed.remove(&key);
        }
    }
}

impl Default for IdempotencyTracker {
    fn default() -> Self {
        Self::with_default_capacity()
    }
}

#[cfg(test)]
#[path = "idempotency/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "idempotency/retention_recovery.rs"]
mod retention_recovery;
