use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExecutorError {
    #[error("executor storage: {0}")]
    Storage(#[from] fjall::Error),
    #[error("executor filesystem: {0}")]
    Io(#[from] std::io::Error),
    #[error("executor codec: {0}")]
    Codec(#[from] postcard::Error),
    #[error("artifact verification: {0}")]
    Artifact(#[from] crate::JournalError),
    #[error("unsupported or mismatched action pack")]
    PackMismatch,
    #[error("registered executor catalog required")]
    CatalogRequired,
    #[error("durable receipt conflict")]
    ReceiptConflict,
    #[error("durable receipt capacity exhausted")]
    Capacity,
    #[error("execution authority mismatch")]
    Unauthorized,
    #[error("scoped grant: {0}")]
    Grant(#[from] vb_core::GrantError),
    #[error("invalid action ticket")]
    InvalidTicket,
    #[error("invalid register input")]
    InvalidInput,
    #[error("executor store is corrupt or incompatible")]
    Corrupt,
    #[error("registered executor conformance failed")]
    Conformance,
    #[error("executor deadline expired; receipt reconciliation required")]
    Timeout,
    #[error("no durable receipt; execution is blocked")]
    ReceiptMissing,
}
