#![forbid(unsafe_code)]

use std::sync::Arc;
use vb_core::ids::WorkflowDigest;
use vb_runtime::admission::{ArtifactStore, StorageArtifactStore};

// Send and Sync are compile-time obligations, independent of journal contents.
const _: fn() = {
    fn require_send_sync<T: Send + Sync>() {}
    require_send_sync::<StorageArtifactStore>
};

#[test]
fn empty_journal_rejects_digest_extremes() -> Result<(), Box<dyn std::error::Error>> {
    let path = tempfile::tempdir()?;
    let journal = vb_storage::FjallJournal::open(path.path(), None)?;
    let store = StorageArtifactStore::new(Arc::new(journal));
    for byte in [0, u8::MAX] {
        assert!(!store.compiled_ir_exists(WorkflowDigest::from_bytes([byte; 32])));
    }
    Ok(())
}
