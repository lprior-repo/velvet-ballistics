mod entry;
mod error;
mod lease;
mod registry;
mod table;
mod types;

pub use error::{OwnedWriterError, OwnedWriterQuarantine};
pub use lease::OwnedWriterLease;
pub(crate) use registry::OwnedWriterRegistry;

use crate::FjallJournal;
use std::sync::Arc;

pub const MAX_OWNED_WRITERS: usize = 65_535;

impl FjallJournal {
    pub fn try_acquire_owned_writer(
        self: &Arc<Self>,
        run: vb_core::RunId,
        requested_capacity: usize,
    ) -> Result<OwnedWriterLease, OwnedWriterError> {
        let capacity = types::Capacity::new(requested_capacity)?;
        let key = self.owned_writers.acquire(run, capacity)?;
        Ok(OwnedWriterLease::new(Arc::clone(self), key))
    }

    pub fn validate_owned_writer(
        self: &Arc<Self>,
        lease: &OwnedWriterLease,
    ) -> Result<(), OwnedWriterError> {
        if !Arc::ptr_eq(self, lease.journal()) {
            return Err(OwnedWriterError::WrongStore);
        }
        self.owned_writers.validate(lease.key)
    }
}

#[cfg(test)]
mod lease_model_tests;
