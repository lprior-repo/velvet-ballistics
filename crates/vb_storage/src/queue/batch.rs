use crate::constants::MAX_BATCH_COUNT;
use crate::error::JournalError;
use crate::events::JournalEvent;

#[derive(Debug)]
pub struct BatchBuilder {
    events: Vec<JournalEvent>,
    cap: usize,
}

impl Default for BatchBuilder {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            cap: MAX_BATCH_COUNT,
        }
    }
}

impl BatchBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            events: Vec::with_capacity(cap),
            cap,
        }
    }

    pub fn push(&mut self, event: JournalEvent) -> Result<(), JournalError> {
        if self.events.len() >= self.cap {
            return Err(JournalError::QueueFull);
        }
        self.events.push(event);
        Ok(())
    }

    #[must_use]
    pub fn cap(&self) -> usize {
        self.cap
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    #[must_use]
    pub fn as_slice(&self) -> &[JournalEvent] {
        &self.events
    }
}
