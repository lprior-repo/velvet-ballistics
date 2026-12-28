#![forbid(unsafe_code)]

use vb_core::RunId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CompletionWatermarkError {
    #[error("completion receipt belongs to wrong run")]
    WrongRun { expected: RunId, actual: RunId },
    #[error("completion sequence must be one-based")]
    InvalidSequence { seq: u64 },
    #[error("completion sequence is duplicate or already drained")]
    Duplicate { seq: u64 },
    #[error("completion watermark queue is full")]
    QueueFull { capacity: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionDrain {
    pub boundary: u64,
    pub drained: Box<[u64]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionWatermark {
    run: RunId,
    boundary: u64,
    max_pending: usize,
    max_waiters: usize,
    pending: Vec<u64>,
    waiters: Vec<u64>,
}

impl CompletionWatermark {
    #[must_use]
    pub fn new(run: RunId, max_pending: usize, max_waiters: usize) -> Self {
        Self {
            run,
            boundary: 0,
            max_pending,
            max_waiters,
            pending: Vec::with_capacity(max_pending),
            waiters: Vec::with_capacity(max_waiters),
        }
    }

    #[must_use]
    pub fn from_boundary(
        run: RunId,
        boundary: u64,
        max_pending: usize,
        max_waiters: usize,
    ) -> Self {
        Self {
            run,
            boundary,
            max_pending,
            max_waiters,
            pending: Vec::with_capacity(max_pending),
            waiters: Vec::with_capacity(max_waiters),
        }
    }

    #[must_use]
    pub const fn boundary(&self) -> u64 {
        self.boundary
    }

    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub fn waiter_len(&self) -> usize {
        self.waiters.len()
    }

    pub fn register_waiter(&mut self, seq: u64) -> Result<(), CompletionWatermarkError> {
        self.validate_sequence(seq)?;
        if seq <= self.boundary || self.waiters.contains(&seq) {
            return Ok(());
        }
        if self.waiters.len() >= self.max_waiters {
            return Err(CompletionWatermarkError::QueueFull {
                capacity: self.max_waiters,
            });
        }
        self.waiters.push(seq);
        Ok(())
    }

    pub fn complete(
        &mut self,
        run: RunId,
        seq: u64,
    ) -> Result<CompletionDrain, CompletionWatermarkError> {
        self.validate_run(run)?;
        self.validate_sequence(seq)?;
        self.reject_duplicate_or_drained(seq)?;
        if self.boundary.checked_add(1) == Some(seq) {
            self.boundary = seq;
            self.waiters.retain(|waiter| *waiter != seq);
            let drained = std::iter::once(seq)
                .chain(std::iter::from_fn(|| self.drain_next()))
                .collect();
            return Ok(CompletionDrain {
                boundary: self.boundary,
                drained,
            });
        }
        self.push_pending(seq)?;
        let drained = self.drain_prefix();
        Ok(CompletionDrain {
            boundary: self.boundary,
            drained: drained.into_boxed_slice(),
        })
    }

    fn validate_run(&self, actual: RunId) -> Result<(), CompletionWatermarkError> {
        if actual == self.run {
            Ok(())
        } else {
            Err(CompletionWatermarkError::WrongRun {
                expected: self.run,
                actual,
            })
        }
    }

    const fn validate_sequence(&self, seq: u64) -> Result<(), CompletionWatermarkError> {
        if seq == 0 {
            Err(CompletionWatermarkError::InvalidSequence { seq })
        } else {
            Ok(())
        }
    }

    fn reject_duplicate_or_drained(&self, seq: u64) -> Result<(), CompletionWatermarkError> {
        if seq <= self.boundary || self.pending.contains(&seq) {
            Err(CompletionWatermarkError::Duplicate { seq })
        } else {
            Ok(())
        }
    }

    fn push_pending(&mut self, seq: u64) -> Result<(), CompletionWatermarkError> {
        if self.pending.len() >= self.max_pending {
            return Err(CompletionWatermarkError::QueueFull {
                capacity: self.max_pending,
            });
        }
        self.pending.push(seq);
        Ok(())
    }

    fn drain_prefix(&mut self) -> Vec<u64> {
        std::iter::from_fn(|| self.drain_next()).collect()
    }

    fn drain_next(&mut self) -> Option<u64> {
        let next = self.boundary.checked_add(1)?;
        self.remove_pending(next).then(|| {
            self.boundary = next;
            self.waiters.retain(|waiter| *waiter != next);
            next
        })
    }

    fn remove_pending(&mut self, seq: u64) -> bool {
        match self.pending.iter().position(|candidate| *candidate == seq) {
            Some(position) => {
                self.pending.swap_remove(position);
                true
            }
            None => false,
        }
    }
}

#[cfg(all(test, not(kani)))]
#[path = "completion_watermark/model_tests.rs"]
mod model_tests;
