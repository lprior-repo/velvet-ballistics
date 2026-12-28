#![forbid(unsafe_code)]

use crate::{
    constants::{DIGEST_BYTES, PREFIX_COMPILED_IR},
    error::JournalError,
};

use crate::journal::FjallJournal;

impl FjallJournal {
    pub fn list_artifacts(&self) -> Result<Vec<vb_core::WorkflowDigest>, JournalError> {
        let prefix = [PREFIX_COMPILED_IR];
        let mut digests = Vec::with_capacity(4);
        for item in self.compiled_ir.prefix(prefix) {
            let raw_key = item.key()?;
            let digest_bytes = raw_key.get(1..).ok_or(JournalError::UnexpectedEof)?;
            let digest_array = <[u8; DIGEST_BYTES]>::try_from(digest_bytes)
                .map_err(|_| JournalError::UnexpectedEof)?;
            digests.push(vb_core::WorkflowDigest::from_bytes(digest_array));
        }
        Ok(digests)
    }
}
