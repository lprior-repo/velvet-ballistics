use vb_core::RunId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnedWriterQuarantine {
    IndeterminateCommit,
    OwnershipUncertain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OwnedWriterError {
    #[error("invalid owned-writer capacity {requested}; maximum {maximum}")]
    InvalidCapacity { requested: usize, maximum: usize },
    #[error("owned-writer capacity {requested} differs from bound {bound}")]
    CapacityMismatch { bound: usize, requested: usize },
    #[error("owned-writer registry contended")]
    Contended,
    #[error("owned-writer registry poisoned")]
    Poisoned,
    #[error("owned-writer table allocation refused")]
    AllocationRefused,
    #[error("owned-writer registry full at capacity {capacity}")]
    Full { capacity: usize },
    #[error("owned writer for run {run:?} already held")]
    Busy { run: RunId },
    #[error("owned writer for run {run:?} quarantined: {reason:?}")]
    Quarantined {
        run: RunId,
        reason: OwnedWriterQuarantine,
    },
    #[error("owned-writer generations exhausted")]
    GenerationExhausted,
    #[error("owned writer belongs to another store")]
    WrongStore,
    #[error("stale owned writer for run {run:?}")]
    StaleOwnership { run: RunId },
    #[error("owned-writer registry invariant failure")]
    RegistryInvariant,
}
