//! Direct adapter regression for changed-only scope and changed-only pack.

use super::test_support::scratch_grant;
use super::{ExecutorError, FjallRegister, RegisterGrant};
use vb_core::WorkflowDigest;
use vb_core::action_pack::{ActionPackDigest, CapabilityScopeSpec};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn changed_scope_only_conflicts_without_extra_effect() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut adapter = FjallRegister::open(dir.path(), 8)?;
    let grant = scratch_grant();
    let first = adapter.execute(&grant, grant.ticket, 42)?;
    assert_eq!(adapter.effect_count()?, 1);
    let changed_scope = RegisterGrant {
        scope: CapabilityScopeSpec {
            namespace: 1,
            key: 2,
        },
        ..grant.clone()
    };
    assert!(matches!(
        adapter.execute(&changed_scope, grant.ticket, 42),
        Err(ExecutorError::ReceiptConflict)
    ));
    assert_eq!(adapter.effect_count()?, 1);
    assert_eq!(adapter.value(grant.scope)?, Some(42));
    assert_eq!(adapter.value(changed_scope.scope)?, None);
    assert_eq!(adapter.reconcile(&grant, grant.ticket, 42)?, first);
    Ok(())
}

#[test]
fn changed_pack_only_conflicts_without_extra_effect() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut adapter = FjallRegister::open(dir.path(), 8)?;
    let grant = scratch_grant();
    let first = adapter.execute(&grant, grant.ticket, 42)?;
    assert_eq!(adapter.effect_count()?, 1);
    let changed_pack = RegisterGrant {
        pack: ActionPackDigest::from_digest(WorkflowDigest::from_bytes([2; 32])),
        ..grant.clone()
    };
    assert!(matches!(
        adapter.execute(&changed_pack, grant.ticket, 42),
        Err(ExecutorError::ReceiptConflict)
    ));
    assert_eq!(adapter.effect_count()?, 1);
    assert_eq!(adapter.value(grant.scope)?, Some(42));
    assert_eq!(adapter.reconcile(&grant, grant.ticket, 42)?, first);
    Ok(())
}

#[test]
fn register_rejects_trailing_bytes_in_target_receipt_and_metadata() -> TestResult {
    use fjall::{Database, KeyspaceCreateOptions, PersistMode};

    let dir = tempfile::tempdir()?;
    let grant = scratch_grant();
    {
        let mut adapter = FjallRegister::open(dir.path(), 8)?;
        adapter.execute(&grant, grant.ticket, 42)?;
    }

    let scope_key = postcard::to_allocvec(&grant.scope)?;

    // 1. Trailing byte in target value -> value() returns Corrupt.
    let orig_target = {
        let db = Database::builder(dir.path()).open()?;
        let targets = db.keyspace("register_targets_v1", KeyspaceCreateOptions::default)?;
        let raw = targets
            .get(&scope_key)?
            .ok_or("missing target row")?
            .to_vec();
        let mut corrupted = raw.clone();
        corrupted.push(0xFF);
        targets.insert(&scope_key, corrupted)?;
        db.persist(PersistMode::SyncAll)?;
        raw
    };
    {
        let adapter = FjallRegister::open(dir.path(), 8)?;
        assert!(matches!(
            adapter.value(grant.scope),
            Err(ExecutorError::Corrupt)
        ));
    }
    {
        let db = Database::builder(dir.path()).open()?;
        let targets = db.keyspace("register_targets_v1", KeyspaceCreateOptions::default)?;
        targets.insert(&scope_key, orig_target)?;
        db.persist(PersistMode::SyncAll)?;
    }

    // 2. Trailing byte in receipt value -> reconcile() returns Corrupt.
    let (receipt_key, orig_receipt) = {
        let db = Database::builder(dir.path()).open()?;
        let receipts = db.keyspace("register_receipts_v1", KeyspaceCreateOptions::default)?;
        let entry = receipts.iter().next().ok_or("missing receipt row")?;
        let (k, v) = entry.into_inner()?;
        let key_vec = k.to_vec();
        let val_vec = v.to_vec();
        let mut corrupted = val_vec.clone();
        corrupted.push(0xFF);
        receipts.insert(&key_vec, corrupted)?;
        db.persist(PersistMode::SyncAll)?;
        (key_vec, val_vec)
    };
    {
        let mut adapter = FjallRegister::open(dir.path(), 8)?;
        assert!(matches!(
            adapter.reconcile(&grant, grant.ticket, 42),
            Err(ExecutorError::Corrupt)
        ));
    }
    {
        let db = Database::builder(dir.path()).open()?;
        let receipts = db.keyspace("register_receipts_v1", KeyspaceCreateOptions::default)?;
        receipts.insert(receipt_key, orig_receipt)?;
        db.persist(PersistMode::SyncAll)?;
    }

    // 3. Trailing byte in metadata state -> open() returns Corrupt.
    {
        let db = Database::builder(dir.path()).open()?;
        let metadata = db.keyspace("register_metadata_v1", KeyspaceCreateOptions::default)?;
        let raw = metadata
            .get(b"state")?
            .ok_or("missing metadata row")?
            .to_vec();
        let mut corrupted = raw;
        corrupted.push(0xFF);
        metadata.insert(b"state", corrupted)?;
        db.persist(PersistMode::SyncAll)?;
    }
    assert!(matches!(
        FjallRegister::open(dir.path(), 8),
        Err(ExecutorError::Corrupt)
    ));

    Ok(())
}
