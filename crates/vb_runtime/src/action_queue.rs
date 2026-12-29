use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use vb_core::action::ActionTicket;

pub const MAX_ACTION_COMPLETION_QUEUE_CAPACITY: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionQueueCapacity(usize);

impl ActionQueueCapacity {
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }

    #[must_use]
    pub const fn new_unchecked(capacity: usize) -> Self {
        Self(capacity)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidActionQueueCapacity {
    Zero,
    AboveMaximum { maximum: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ActionQueueError {
    QueueFull {
        capacity: ActionQueueCapacity,
    },
    InvalidCapacity {
        requested: usize,
        reason: InvalidActionQueueCapacity,
    },
}

#[derive(Debug)]
pub struct BoundedActionCompletionQueue {
    inner: std::sync::Mutex<Inner>,
    capacity: ActionQueueCapacity,
    backpressure_tx: Option<SyncSender<BackpressureWarning>>,
}

#[derive(Debug, Clone)]
struct Inner {
    items: VecDeque<ActionTicket>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BackpressureWarningOutcome {
    Delivered,
    NotSent,
    ChannelFull,
    ChannelDisconnected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackpressureWarning {
    pub depth: usize,
    pub capacity: usize,
}

mod depth;

include!("action_queue/queue.rs");

include!("action_queue/unit_tests.rs");

#[cfg(test)]
#[path = "action_queue/tests/bounded_queue_tests.rs"]
mod bounded_queue_tests;
