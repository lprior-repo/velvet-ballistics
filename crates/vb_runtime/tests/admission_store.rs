#![forbid(unsafe_code)]

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

use std::sync::Arc;
use vb_core::ids::WorkflowDigest;
use vb_runtime::admission::{ArtifactStore, StorageArtifactStore};

// Send and Sync are compile-time obligations, independent of journal contents.
const _: fn() = {
    fn require_send_sync<T: Send + Sync>() {}
    require_send_sync::<StorageArtifactStore>
};

#[test]
fn empty_journal_rejects_digest_extremes() -> test_assertions::TestResult {
    let path = tempfile::tempdir()?;
    let journal = vb_storage::FjallJournal::open(path.path(), None)?;
    let store = StorageArtifactStore::new(Arc::new(journal));
    for byte in [0, u8::MAX] {
        check_condition!(!store.compiled_ir_exists(WorkflowDigest::from_bytes([byte; 32])));
    }
    Ok(())
}
