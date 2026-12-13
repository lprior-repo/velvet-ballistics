use crate::primitives::collect::CollectStatesCheckpointV1Error;
use vb_core::frame::RunFrameCheckpointV1Error;
use vb_core::root_bundle::OwnedRootBundleError;

#[derive(Debug, thiserror::Error)]
pub enum RunContinuationError {
    #[error("unsupported continuation version {version}")]
    UnsupportedVersion { version: u16 },
    #[error("continuation codec failure: {0}")]
    Codec(#[from] postcard::Error),
    #[error("continuation payload has trailing bytes")]
    TrailingBytes,
    #[error("continuation digest mismatch")]
    Digest,
    #[error("continuation content identity mismatch")]
    Identity,
    #[error("continuation attempt mismatch")]
    AttemptIdentity,
    #[error("continuation prior sequence mismatch")]
    SequenceIdentity,
    #[error("continuation workflow mismatch")]
    WorkflowIdentity,
    #[error("continuation historical admission mismatch")]
    Admission,
    #[error("continuation action contracts mismatch")]
    Contracts,
    #[error("continuation aggregate budget validation failed: {0:?}")]
    Budget(#[source] Box<vb_core::budget::AggregateBudgetError>),
    #[error("continuation counters differ from canonical admitted bounds")]
    CounterBounds,
    #[error("continuation frame dimensions mismatch")]
    Dimensions,
    #[error("unsupported continuation boundary")]
    UnsupportedBoundary,
    #[error("continuation has unsupported in-flight state")]
    InFlight,
    #[error("continuation terminal Collect state is inconsistent")]
    CollectState,
    #[error("continuation compiled boundary state mismatch")]
    BoundaryState,
    #[error("continuation original owned arena prefix mismatch")]
    OwnedPrefix,
    #[error("continuation original owned root mismatch")]
    OwnedRoot,
    #[error("continuation frame validation failed: {0:?}")]
    Frame(RunFrameCheckpointV1Error),
    #[error("continuation Collect checkpoint failed: {0:?}")]
    CollectCheckpoint(CollectStatesCheckpointV1Error),
    #[error("continuation runtime store validation failed: {0}")]
    RuntimeStore(#[source] Box<OwnedRootBundleError>),
    #[error("continuation core validation failed: {0}")]
    Core(#[from] vb_core::CoreError),
    #[error("continuation storage authority failed: {0}")]
    Storage(#[source] Box<vb_storage::JournalError>),
    #[error("continuation engine validation failed: {0}")]
    Engine(#[source] Box<crate::engine::RuntimeEngineError>),
    #[error("continuation admission validation failed: {0}")]
    Runtime(#[source] Box<crate::RuntimeError>),
}

impl From<OwnedRootBundleError> for RunContinuationError {
    fn from(error: OwnedRootBundleError) -> Self {
        Self::RuntimeStore(Box::new(error))
    }
}

impl From<vb_storage::JournalError> for RunContinuationError {
    fn from(error: vb_storage::JournalError) -> Self {
        Self::Storage(Box::new(error))
    }
}

impl From<crate::RuntimeError> for RunContinuationError {
    fn from(error: crate::RuntimeError) -> Self {
        Self::Runtime(Box::new(error))
    }
}
