use vb_core::value_store::transport::CheckpointTransportError;

#[derive(Debug, thiserror::Error)]
pub enum CarrierError {
    #[error(transparent)]
    Storage(#[from] crate::JournalError),
    #[error(transparent)]
    Bounds(#[from] CheckpointTransportError),
    #[error("malformed continuation carrier: {0}")]
    Malformed(&'static str),
    #[error("unsupported continuation {field} version {version}")]
    Version { field: &'static str, version: u16 },
    #[error("continuation identity mismatch: {0}")]
    Identity(&'static str),
    #[error("continuation component digest mismatch")]
    Digest,
    #[error("continuation operation account closed or already used")]
    AccountClosed,
}
