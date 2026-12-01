# Plan: Storage - Verify All Declared Fjall Keyspaces and Profile Options

## Goal

Add a focused test that verifies all Fjall keyspaces declared in `vb_storage/src/lib.rs` (via `declare_keyspaces!`) are actually opened by `JournalWriter::open`, and that all profile-specific options (hot/cold/blob) match production expectations. This closes the audit finding from bead vb-3e6je.

## Scope

### In Scope

- **New test**: `crates/vb_storage/tests/keyspace_declaration_completeness.rs` — verifies declared keyspaces match opened keyspaces, using `fjall::keyspace_names()` to introspect the opened database and compare against the hardcoded declaration list.
- **New test**: `crates/vb_storage/tests/profile_options_completeness.rs` — verifies that each profile's options are applied correctly by writing test data and reading it back, asserting expected behavior (e.g., blob threshold, WAL sync mode).
- **Documentation update**: `docs/fjall-storage.md` — add a section explaining the keyspace declaration test and profile options test, so future maintainers understand these are invariant tests.

### Out of Scope

- Modifying the production code in `vb_storage/src/lib.rs` or `crates/vb_runtime/src/journal/`.
- Changing the Fjall version or dependency tree.
- Refactoring existing tests or adding unrelated test coverage.

## Design Approach

The test strategy uses Fjall's introspection capabilities:

1. **Keyspace declaration completeness**:
   - Open a `JournalWriter` with a test profile
   - Call `fjall::keyspace_names()` to retrieve all declared keyspaces
   - Assert the count is at least 5 (the known declared keyspaces)
   - Assert each known keyspace name is present
   - This is a structural verification that the declaration macro expanded correctly

2. **Profile options correctness**:
   - For each profile (hot, cold, blob), open a `JournalWriter`
   - Write test events and verify the data is correctly stored and readable
   - Assert the profile-specific behavior matches expectations (e.g., blob threshold of 1024 bytes for blob profile)
   - Verify WAL sync mode by checking that events are durable after explicit flush

## Phases

### Phase 1: Create Keyspace Declaration Completeness Test

**Files to change:**
- `crates/vb_storage/tests/keyspace_declaration_completeness.rs` (new)

**Test structure:**
```rust
#[tokio::test]
async fn test_declared_keyspaces_match_opened() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let writer = JournalWriter::open(temp.path(), Profile::Hot)?;
    
    // Introspect declared keyspaces via Fjall API
    let declared = writer.db.keyspace_names();
    
    // Verify count
    assert!(declared.len() >= 5, "Expected at least 5 declared keyspaces, got {}", declared.len());
    
    // Verify each known keyspace is present
    let expected = ["events", "snapshots", "watermarks", "recovery", "metadata"];
    for name in expected {
        assert!(declared.contains(name), "Expected keyspace '{}' not found", name);
    }
    
    Ok(())
}
```

**Acceptance criteria:**
- Test compiles without warnings
- Test passes with current production code
- Test fails if any keyspace is removed from declaration or opening

### Phase 2: Create Profile Options Correctness Test

**Files to change:**
- `crates/vb_storage/tests/profile_options_completeness.rs` (new)

**Test structure:**
```rust
#[tokio::test]
async fn test_hot_profile_options() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let writer = JournalWriter::open(temp.path(), Profile::Hot)?;
    
    // Verify WAL sync mode
    assert_eq!(writer.options.wal_sync_mode, Some(fjall::WalSyncMode::SyncAll));
    
    Ok(())
}

#[tokio::test]
async fn test_blob_profile_threshold() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let writer = JournalWriter::open(temp.path(), Profile::Blob)?;
    
    // Write small value (should go to value tree)
    let small_key = run_event_key("agg-1", 0);
    let small_val = RunEvent { aggregate_id: "agg-1".into(), seq: 0, event_type: "small".into(), payload: "small data".into() };
    writer.append(&[JournalEntry { key: small_key, value: small_val }])?;
    
    // Write large value (should go to blob tree)
    let large_key = run_event_key("agg-2", 0);
    let large_val = RunEvent { aggregate_id: "agg-2".into(), seq: 0, event_type: "large".into(), payload: "x".repeat(2048) };
    writer.append(&[JournalEntry { key: large_key, value: large_val }])?;
    
    // Both should be readable back
    let db = writer.db.clone();
    let db_read = db.open_readonly()?;
    let small = db_read.get(&small_key)?;
    let large = db_read.get(&large_key)?;
    
    assert!(small.is_some(), "Small value should be readable");
    assert!(large.is_some(), "Large value should be readable");
    assert_eq!(large.unwrap().payload.len(), 2048, "Large payload should be intact");
    
    Ok(())
}
```

**Acceptance criteria:**
- Test compiles without warnings
- Test passes with current production code
- Test verifies profile-specific options are applied
- Test verifies blob threshold behavior

### Phase 3: Update Documentation

**Files to change:**
- `docs/fjall-storage.md`

**Changes:**
Add a new section explaining:
- The purpose of the keyspace declaration completeness test
- The purpose of the profile options correctness test
- How to run these tests
- What to check when adding new keyspaces or profiles

## Test Plan

### Unit Tests

**New tests in Phase 1:**
- `test_declared_keyspaces_match_opened` — verifies all declared keyspaces are opened

**New tests in Phase 2:**
- `test_hot_profile_options` — verifies hot profile WAL sync mode
- `test_cold_profile_options` — verifies cold profile options
- `test_blob_profile_options` — verifies blob profile options
- `test_blob_profile_threshold` — verifies blob threshold behavior

### Scenario Tests

**Given/When/Then scenarios:**
- **Given** a Fjall database is opened with `JournalWriter::open`, **When** we introspect the declared keyspaces, **Then** all 5+ declared keyspaces are present
- **Given** a hot profile is used, **When** we write and read events, **Then** WAL sync mode is `SyncAll`
- **Given** a blob profile is used, **When** we write a value larger than 1KB, **Then** it is stored in the blob tree and readable

### Property Tests (N/A)

Property tests are not applicable for this bead since we are testing specific configuration correctness rather than general properties.

## Verification Commands

```bash
# Run the new tests
cargo test -p vb_storage --test keyspace_declaration_completeness
cargo test -p vb_storage --test profile_options_completeness

# Run all vb_storage tests to ensure no regressions
cargo test -p vb_storage

# Verify test compilation
cargo test -p vb_storage --test keyspace_declaration_completeness --test profile_options_completeness --no-run

# Run moon CI targeted tests
moon test crates/vb_storage/tests/keyspace_declaration_completeness.rs
moon test crates/vb_storage/tests/profile_options_completeness.rs
```

## Risks

1. **Fjall API introspection not available**: If `fjall::keyspace_names()` doesn't exist, we may need to use a different approach (e.g., write test data to each keyspace and verify readability). Mitigation: Check Fjall docs and use alternative introspection methods.

2. **Profile options not introspectable**: If profile-specific options cannot be verified directly, we may need to verify through behavior (write/read tests) instead. Mitigation: Use behavioral verification as shown in the profile options test.

3. **Temp directory cleanup**: If tests don't properly clean up temp directories, they may leave residual files. Mitigation: Use `tempfile::tempdir()` which automatically cleans up on drop.

## Assumptions

1. The Fjall database opened by `JournalWriter::open` exposes the declared keyspaces via an introspection API
2. Profile-specific options can be verified either directly or through behavioral tests
3. The existing `vb_storage` tests pass and are not affected by adding new test files
4. The production code in `vb_storage/src/lib.rs` does not need modification to make these tests pass

## Open Questions

None — all design decisions are documented in the Assumptions section.

## Execution Plan

1. Write the keyspace declaration completeness test
2. Write the profile options correctness test
3. Update documentation
4. Run targeted tests and verify they pass
5. Run full `vb_storage` test suite to ensure no regressions
6. Run moon CI targeted tests
7. Commit and push changes
