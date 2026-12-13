use super::super::RunContinuationError;
use vb_core::value_store::transport::{CheckpointTransportError, TransportUsage};

#[derive(Debug, thiserror::Error)]
#[error("continuation transport failed: {failure}")]
pub struct ContinuationTransportError {
    #[source]
    pub failure: TransportFailure,
    pub usage: TransportUsage,
    pub strong_decode_started: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum TransportFailure {
    #[error(transparent)]
    Bounds(#[from] CheckpointTransportError),
    #[error("bounded continuation encoding failed: {0}")]
    Encoding(#[from] postcard::Error),
    #[error("unsupported continuation transport version {0}")]
    UnsupportedVersion(u64),
    #[error("continuation transport integrity mismatch")]
    Integrity,
    #[error(transparent)]
    Strong(Box<RunContinuationError>),
}

impl From<RunContinuationError> for TransportFailure {
    fn from(error: RunContinuationError) -> Self {
        Self::Strong(Box::new(error))
    }
}
