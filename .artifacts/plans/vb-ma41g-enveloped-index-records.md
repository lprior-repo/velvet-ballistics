# Plan: Store enveloped index records instead of empty marker bytes

## Summary

Replace empty marker bytes stored in index keyspaces (`index_status`, `index_workflow`, `index_action`) with properly enveloped records using `MAGIC_INDEX_RECORD` (0x5642_4958, ASCII "VBIX"), `RecordKind::IndexUpdate` (id=50), and the existing record envelope infrastructure. This provides CRC protection, schema version validation, magic byte validation, and typed decoding for all index records.

## Contract

### Preconditions
- Existing index keyspaces (`index_status`, `index_workflow`, `index_action`) are open and writable
- All three index keyspaces currently store empty `Vec::<u8>::new()` values
- `MAGIC_INDEX_RECORD` (0x5642_4958) and `RecordKind::IndexUpdate` (id=50) already exist in `crates/vb_storage/src/constants.rs` and `crates/vb_storage/src/records/kind.rs`

### Postconditions
- All index record writes produce enveloped values with magic, kind, schema version, sequence, CRC, and payload
- All index record reads validate magic, kind, CRC, and schema version before returning data
- Backward compatibility with existing empty marker values is maintained via migration
- Type validation distinguishes `IndexStatus`, `IndexWorkflow`, and `IndexAction` records
- Corruption detection reports typed errors for each validation failure

### Invariants
- Every byte stored in an index keyspace has a valid envelope (magic + CRC + schema version)
- Envelope sequence field matches the run ID for index records associated with a run
- Envelope kind is always `RecordKind::IndexUpdate` (50) for all index records
- Empty marker bytes from pre-migration values are automatically detected and treated as valid (backward compat)
- Payload size is bounded and validated during encoding

### Error Cases
- Corrupted magic bytes → `JournalError::RecordMagicMismatch`
- Corrupted CRC → `JournalError::RecordCrcMismatch`
- Unknown schema version → `JournalError::RecordSchemaVersion`
- Wrong record kind → `JournalError::RecordKindMismatch`
- Payload decode failure → `JournalError::PostcardDecodeFailed`
- Payload exceeds max size → `JournalError::PayloadTooLarge`

## EARS Requirements

### Basic
**REQ-001** When an index record is written, then the record value includes an envelope with magic bytes, schema version, record kind, sequence number, and CRC checksum.

**REQ-002** When an index record is read, then the reader validates the envelope magic, CRC, schema version, and record kind before returning the decoded payload.

### Event-Driven
**REQ-003** When a corrupted index record is encountered during a read, then the storage layer returns a typed `JournalError` indicating which validation failed.

### Temporal
**REQ-004** Until migration is complete, empty marker values from pre-enveloped index records are detected and treated as valid.

### Optional
**REQ-005** When a caller reads an index record, then the returned payload contains the typed index data (state/timestamp/run for status; workflow_id/run for workflow; action_id/run/step for action).

### Unwanted Behavior
**REQ-006** An index record with corrupted bytes must not decode silently to garbage values; it must fail validation with a typed error.

**REQ-007** An index record with the wrong magic bytes must not be accepted as valid even if the CRC matches.

**REQ-008** A record with a valid CRC but wrong schema version must not be accepted as valid.

## Design Decisions

### Payload Design
Since index keys encode all identifying information (state, run_id, workflow_id, etc.), index record payloads are lightweight structs that provide:
1. Redundancy for corruption detection (CRC over value, not just key)
2. Typed validation that the value matches expectations
3. Schema versioning capability for future changes

### Index Record Payload Types
```rust
// crates/vb_storage/src/records/index.rs

/// Status index record payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexStatusRecord {
    /// Run identifier.
    pub run: u64,
    /// State byte.
    pub state: u8,
    /// Optional timestamp in milliseconds.
    pub timestamp_ms: Option<u64>,
}

/// Workflow index record payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexWorkflowRecord {
    /// Run identifier.
    pub run: u64,
    /// Workflow identifier.
    pub workflow: u64,
}

/// Action index record payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexActionRecord {
    /// Run identifier.
    pub run: u64,
    /// Action identifier.
    pub action: u64,
    /// Step index within the run.
    pub step: u32,
}
```

### Key Functions to Modify

1. **`crates/vb_storage/src/batch/putters.rs`** - Add envelope encoding to `put_status_index`, `put_workflow_index`, `put_action_index`
2. **`crates/vb_storage/src/batch/getters.rs`** - Add envelope decoding to `get_status_index`, `get_workflow_index`, `get_action_index`
3. **`crates/vb_storage/src/indices.rs`** - Add envelope encoding/decoding to public API methods
4. **`crates/vb_storage/src/index_scan.rs`** - Add envelope validation to index scan operations

### New Module
**`crates/vb_storage/src/records/index.rs`** - Index record payload types and validation functions:
- `encode_index_status_record(run, state, timestamp)` → `Result<Vec<u8>>`
- `decode_index_status_record(bytes)` → `Result<IndexStatusRecord>`
- `encode_index_workflow_record(run, workflow)` → `Result<Vec<u8>>`
- `decode_index_workflow_record(bytes)` → `Result<IndexWorkflowRecord>`
- `encode_index_action_record(run, action, step)` → `Result<IndexActionRecord>`
- `decode_index_action_record(bytes)` → `Result<IndexActionRecord>`
- `is_empty_marker(bytes)` → `bool` (backward compat check)

## Files to Change

| File | Change |
|------|--------|
| `crates/vb_storage/src/records/index.rs` | **NEW** - Index record payload types and encode/decode functions |
| `crates/vb_storage/src/records/mod.rs` | Add `pub mod index;` and re-exports |
| `crates/vb_storage/src/batch/putters.rs` | Encode envelope in `put_status_index`, `put_workflow_index`, `put_action_index` |
| `crates/vb_storage/src/batch/getters.rs` | Decode envelope in `get_status_index`, `get_workflow_index`, `get_action_index` |
| `crates/vb_storage/src/indices.rs` | Encode/decode in public index methods (`set_status_index`, etc.) |
| `crates/vb_storage/src/index_scan.rs` | Validate envelope in `scan_status_index` and `scan_action_index` |
| `crates/vb_storage/src/index_maintenance_tests.rs` | Update/add tests for enveloped records |
| `crates/vb_storage/src/index_tests.rs` | Update/add tests for enveloped records |
| `crates/vb_storage/src/batch/mod.rs` | Update exports if new public functions are needed |

## Test Plan

### Unit Tests
1. **Index status record round-trip**: Encode and decode `IndexStatusRecord`, verify payload matches original
2. **Index workflow record round-trip**: Encode and decode `IndexWorkflowRecord`, verify payload matches original
3. **Index action record round-trip**: Encode and decode `IndexActionRecord`, verify payload matches original
4. **CRC validation**: Corrupt bytes of an encoded record, verify CRC mismatch error
5. **Magic validation**: Modify magic bytes of an encoded record, verify magic mismatch error
6. **Schema version validation**: Modify schema version, verify version error
7. **Kind validation**: Modify record kind, verify kind error
8. **Empty marker detection**: Verify backward compatibility with empty byte arrays
9. **Payload size validation**: Verify max payload size enforcement

### Integration / Scenario Tests
10. **Write and read index status**: Put status index record, read it back, verify data
11. **Write and read index workflow**: Put workflow index record, read it back, verify data
12. **Write and read index action**: Put action index record, read it back, verify data
13. **Scan status index with enveloped records**: Scan multiple status records, verify all read correctly
14. **Scan action index with enveloped records**: Scan multiple action records, verify all read correctly
15. **Mixed old and new records**: Write some old-style (empty) and some new-style records, verify both can be read
16. **Corruption detection in integration**: Write record, corrupt on disk, read and verify error
17. **Batch write and read**: Write multiple index records in a batch, read them all back
18. **Index maintenance with enveloped records**: Run index maintenance operations on enveloped records

### Property Tests (proptest)
19. **Round-trip for all index types**: Generate random index values, encode, decode, verify round-trip
20. **CRC covers all bytes**: Generate random bytes, corrupt at random position, verify CRC catches it
21. **Magic validation across all bytes**: Generate random bytes, modify magic at random position, verify error
22. **Schema version range**: Generate random schema versions, verify valid range accepted, invalid range rejected

## Acceptance Criteria

| Criterion | Test/Command |
|-----------|--------------|
| All index writes produce enveloped records | Test cases 10-12, 17 |
| All index reads validate envelope before returning | Test cases 10-14, 18 |
| Empty markers still read correctly (backward compat) | Test case 15 |
| Corruption produces typed errors, not garbage | Test cases 4-8, 16 |
| Existing index maintenance tests pass | Test case 18 |
| No regression in existing tests | Run all tests in `crates/vb_storage` |
| Code follows project conventions (no unsafe, no unwrap in first-party code) | Manual review |

## Phases

### Phase 1: Index Record Types and Functions
- Create `crates/vb_storage/src/records/index.rs` with payload types
- Implement encode/decode functions for each index type
- Add `is_empty_marker` backward compatibility helper
- **Verification**: Unit tests 1-9 pass

### Phase 2: Write Path Updates
- Update `put_status_index` in `batch/putters.rs` to encode envelope
- Update `put_workflow_index` in `batch/putters.rs` to encode envelope
- Update `put_action_index` in `batch/putters.rs` to encode envelope
- Update public API methods in `indices.rs` to encode envelope
- **Verification**: Integration tests 10-12, 17 pass

### Phase 3: Read Path Updates
- Update `get_status_index` in `batch/getters.rs` to decode and validate envelope
- Update `get_workflow_index` in `batch/getters.rs` to decode and validate envelope
- Update `get_action_index` in `batch/getters.rs` to decode and validate envelope
- Update scan operations in `index_scan.rs` to validate envelopes
- Update public API methods in `indices.rs` to decode envelope
- **Verification**: Integration tests 13-14, 18 pass

### Phase 4: Backward Compatibility and Migration
- Implement empty marker detection in all read paths
- Add migration test (mixed old and new records)
- **Verification**: Integration test 15 passes

### Phase 5: Testing and Validation
- Run all existing index tests
- Add property tests for envelope validation
- Run full test suite for `crates/vb_storage`
- **Verification**: All tests pass, no regressions

## Risks and Assumptions

### Risks
1. **Performance impact**: Envelope adds ~64 bytes per index record. Index records are small, so this could double the size. Mitigation: Index records are read-heavy, not write-heavy; CRC validation is fast.
2. **Backward compatibility**: Existing deployed databases may have old empty-marker values. Mitigation: Detect and accept empty values until migration is run.
3. **Serialization compatibility**: Index keys encode data that payloads also contain. Both must be consistent. Mitigation: Validate payload matches key data on reads.

### Assumptions
1. `MAGIC_INDEX_RECORD` and `RecordKind::IndexUpdate` are stable and won't be changed
2. The `encode_record` and `decode_record` functions in `codec/mod.rs` are correct and well-tested
3. Index keyspace operations are the only way index records are written (no direct writes by other code)
4. Existing tests can be updated incrementally as the implementation progresses
