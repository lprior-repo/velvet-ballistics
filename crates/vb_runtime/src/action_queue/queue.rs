impl BoundedActionCompletionQueue {
    pub fn new(capacity: usize) -> Result<Self, ActionQueueError> {
        let capacity = parse_capacity(capacity)?;
        Ok(Self {
            inner: std::sync::Mutex::new(Inner {
                items: VecDeque::with_capacity(capacity.get()),
            }),
            capacity,
            backpressure_tx: None,
        })
    }

    pub fn new_infallible(capacity: usize) -> Self {
        let capacity = ActionQueueCapacity::new_unchecked(capacity);
        Self {
            inner: std::sync::Mutex::new(Inner {
                items: VecDeque::with_capacity(capacity.get()),
            }),
            capacity,
            backpressure_tx: None,
        }
    }

    pub fn with_backpressure_infallible(capacity: usize) -> (Self, Receiver<BackpressureWarning>) {
        let capacity = ActionQueueCapacity::new_unchecked(capacity);
        let (tx, rx) = std::sync::mpsc::sync_channel(capacity.get());
        (
            Self {
                inner: std::sync::Mutex::new(Inner {
                    items: VecDeque::with_capacity(capacity.get()),
                }),
                capacity,
                backpressure_tx: Some(tx),
            },
            rx,
        )
    }

    pub fn with_backpressure(
        capacity: usize,
    ) -> Result<(Self, Receiver<BackpressureWarning>), ActionQueueError> {
        let capacity = parse_capacity(capacity)?;
        let (tx, rx) = std::sync::mpsc::sync_channel(capacity.get());
        Ok((
            Self {
                inner: std::sync::Mutex::new(Inner {
                    items: VecDeque::with_capacity(capacity.get()),
                }),
                capacity,
                backpressure_tx: Some(tx),
            },
            rx,
        ))
    }

    pub fn enqueue(&self, ticket: ActionTicket) -> Result<(), ActionQueueError> {
        self.enqueue_with_backpressure_warning_outcome(ticket).0
    }

    pub fn enqueue_with_backpressure_warning_outcome(
        &self,
        ticket: ActionTicket,
    ) -> (Result<(), ActionQueueError>, BackpressureWarningOutcome) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if inner.items.len() >= self.capacity.get() {
            return (
                Err(ActionQueueError::QueueFull {
                    capacity: self.capacity,
                }),
                BackpressureWarningOutcome::NotSent,
            );
        }

        inner.items.push_back(ticket);

        let depth = inner.items.len();
        (Ok(()), self.backpressure_warning_outcome(depth))
    }

    fn backpressure_warning_outcome(&self, depth: usize) -> BackpressureWarningOutcome {
        let threshold = backpressure_threshold(self.capacity);
        if depth >= threshold {
            match self.backpressure_tx {
                Some(ref tx) => match tx.try_send(BackpressureWarning {
                    depth,
                    capacity: self.capacity.get(),
                }) {
                    Ok(()) => BackpressureWarningOutcome::Delivered,
                    Err(TrySendError::Full(_)) => BackpressureWarningOutcome::ChannelFull,
                    Err(TrySendError::Disconnected(_)) => {
                        BackpressureWarningOutcome::ChannelDisconnected
                    }
                },
                None => BackpressureWarningOutcome::NotSent,
            }
        } else {
            BackpressureWarningOutcome::NotSent
        }
    }

    #[must_use]
    pub fn dequeue(&self) -> Option<ActionTicket> {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        inner.items.pop_front()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        match self.inner.lock() {
            Ok(guard) => guard.items.len(),
            Err(poisoned) => poisoned.into_inner().items.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.len() >= self.capacity.get()
    }

    #[must_use]
    pub fn remaining_capacity(&self) -> usize {
        self.capacity.get().saturating_sub(self.len())
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity.get()
    }
}

fn parse_capacity(capacity: usize) -> Result<ActionQueueCapacity, ActionQueueError> {
    if capacity == 0 {
        return Err(ActionQueueError::InvalidCapacity {
            requested: capacity,
            reason: InvalidActionQueueCapacity::Zero,
        });
    }

    if capacity > MAX_ACTION_COMPLETION_QUEUE_CAPACITY {
        return Err(ActionQueueError::InvalidCapacity {
            requested: capacity,
            reason: InvalidActionQueueCapacity::AboveMaximum {
                maximum: MAX_ACTION_COMPLETION_QUEUE_CAPACITY,
            },
        });
    }

    Ok(ActionQueueCapacity(capacity))
}

fn backpressure_threshold(capacity: ActionQueueCapacity) -> usize {
    let raw = capacity.get();
    let threshold = usize::checked_mul(raw, 8)
        .and_then(|scaled| usize::checked_add(scaled, 9))
        .and_then(|numerator| usize::checked_div(numerator, 10));
    match threshold {
        Some(value) => value.max(1),
        None => raw,
    }
}
