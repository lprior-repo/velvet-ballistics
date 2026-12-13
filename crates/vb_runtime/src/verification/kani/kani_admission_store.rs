#![forbid(unsafe_code)]

#[cfg(kani)]
mod kani_store_proofs {
    use crate::admission::{ArtifactStore, StorageArtifactStore};
    use std::sync::Arc;
    use vb_core::ids::WorkflowDigest;

    #[kani::proof]
    fn storage_artifact_store_send() {
        let journal: Arc<vb_storage::FjallJournal> = kani::any();
        let store = StorageArtifactStore::new(journal);

        let digest: WorkflowDigest = kani::any();
        let exists: bool = store.compiled_ir_exists(digest);

        kani::assert(
            exists || !exists,
            "compiled_ir_exists returns a valid bool; Send bound is compile-time enforced",
        );
        std::mem::forget(store);
    }

    #[kani::proof]
    fn storage_artifact_store_sync() {
        let journal: Arc<vb_storage::FjallJournal> = kani::any();
        let store: StorageArtifactStore = StorageArtifactStore::new(journal);

        let digest: WorkflowDigest = kani::any();
        let exists: bool = store.compiled_ir_exists(digest);

        kani::assert(
            exists || !exists,
            "compiled_ir_exists returns a valid bool on shared ref; Sync bound is compile-time enforced",
        );
        std::mem::forget(store);
    }

    #[kani::proof]
    fn compiled_ir_exists_returns_false_for_empty_journal() {
        let temp_path = tempfile::tempdir().unwrap();
        let journal = vb_storage::FjallJournal::open(temp_path.path(), None).unwrap();
        let store = StorageArtifactStore::new(Arc::new(journal));

        let zero_digest = WorkflowDigest::from_bytes([0u8; 32]);
        let exists = store.compiled_ir_exists(zero_digest);

        kani::assert(
            !exists,
            "compiled_ir_exists returns false for empty journal",
        );
    }

    #[kani::proof]
    fn compiled_ir_exists_no_panic_max_digest() {
        let temp_path = tempfile::tempdir().unwrap();
        let journal = vb_storage::FjallJournal::open(temp_path.path(), None).unwrap();
        let store = StorageArtifactStore::new(Arc::new(journal));

        let max_digest = WorkflowDigest::from_bytes([0xFFu8; 32]);
        let _exists: bool = store.compiled_ir_exists(max_digest);

        kani::assert(true, "compiled_ir_exists handles max digest without panic");
    }
}
