use crate::value_store::value_bounds;
const MAX_OPERATION_BYTES: usize = 67_108_864;
const MAX_OPERATION_WORK: usize = 16_777_216;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TransportUsage {
    pub allocation_bytes: usize,
    pub work: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CheckpointTransportError {
    #[error("invalid transport limit")]
    InvalidLimit,
    #[error("transport arithmetic overflow")]
    Overflow,
    #[error("transport bound exceeded: {0}")]
    Bound(&'static str),
    #[error("transport budget exceeded: {0}")]
    Budget(&'static str),
    #[error("malformed transport bytes: {0}")]
    Malformed(&'static str),
    #[error("transport allocation failed")]
    Allocation,
}

#[derive(Debug)]
pub struct CheckpointTransportBudget {
    allocation_limit: usize,
    work_limit: usize,
    usage: TransportUsage,
}

impl CheckpointTransportBudget {
    pub fn new(
        allocation_limit: usize,
        work_limit: usize,
    ) -> Result<Self, CheckpointTransportError> {
        if !value_bounds::budget(allocation_limit, MAX_OPERATION_BYTES)
            || !value_bounds::budget(work_limit, MAX_OPERATION_WORK)
        {
            return Err(CheckpointTransportError::InvalidLimit);
        }
        Ok(Self {
            allocation_limit,
            work_limit,
            usage: TransportUsage::default(),
        })
    }

    pub fn reserve(&mut self, count: usize, width: usize) -> Result<(), CheckpointTransportError> {
        let bytes = count
            .checked_mul(width)
            .ok_or(CheckpointTransportError::Overflow)?;
        let total = self
            .usage
            .allocation_bytes
            .checked_add(bytes)
            .ok_or(CheckpointTransportError::Overflow)?;
        if total > self.allocation_limit {
            return Err(CheckpointTransportError::Budget("allocation_bytes"));
        }
        self.usage.allocation_bytes = total;
        Ok(())
    }

    pub fn work(&mut self, count: usize) -> Result<(), CheckpointTransportError> {
        let total = self
            .usage
            .work
            .checked_add(count)
            .ok_or(CheckpointTransportError::Overflow)?;
        if total > self.work_limit {
            return Err(CheckpointTransportError::Budget("work"));
        }
        self.usage.work = total;
        Ok(())
    }

    #[must_use]
    pub const fn usage(&self) -> TransportUsage {
        self.usage
    }
}
