mod capture;
mod encode;
mod error;
mod operation;
mod preflight;
mod reference;
mod workflow;

pub use error::{ContinuationTransportError, TransportFailure};
use vb_core::value_store::transport::{CheckpointTransportError, TransportUsage};

pub const MAX_CONTINUATION_COMPONENT_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, Copy)]
pub struct ContinuationTransportLimits {
    pub(super) component: usize,
    pub(super) allocation: usize,
    pub(super) work: usize,
}

impl ContinuationTransportLimits {
    pub fn new(
        component: usize,
        allocation: usize,
        work: usize,
    ) -> Result<Self, CheckpointTransportError> {
        if component <= 32 || component > MAX_CONTINUATION_COMPONENT_BYTES {
            return Err(CheckpointTransportError::InvalidLimit);
        }
        vb_core::value_store::transport::CheckpointTransportBudget::new(allocation, work)?;
        Ok(Self {
            component,
            allocation,
            work,
        })
    }
}

#[derive(Debug)]
pub struct BoundedContinuationPayload {
    bytes: Vec<u8>,
    usage: TransportUsage,
}

impl BoundedContinuationPayload {
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub const fn usage(&self) -> TransportUsage {
        self.usage
    }
}
