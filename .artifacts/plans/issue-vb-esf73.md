# Plan: vb-esf73 — Corrupt Latest Snapshot Fallback / Fail-Closed Contract Tests

## Repository
`lprior-repo/velvet-ballistics`

## Goal
Close the audited test-coverage gap: the behavior of `events_for_run` when the **latest durable snapshot is corrupt** is fail-closed but lacks explicit, comprehensive tests asserting the exact error types and taint diagnostics. Add targeted unit tests, Given/When/Then scenario tests, and property tests that prove the fail-closed contract, including persist/reopen crash-simulation evidence for Fjall durability. The contract is: **when the latest snapshot is corrupt, recovery fails closed with a typed error — there is no fallback to a prior snapshot.**

## Scope

**In scope:**
- Unit tests asserting specific error types (BadMagic, PayloadDigestMismatch, PostcardDecodeFailed, SequenceGap, WrongRun) for corrupt snapshot scenarios
- Given/When/Then BDD-style tests for the fail-closed contract
- Property tests for snapshot corruption (taint metadata propagation)
- Persist/reopen/crash-simulation tests proving Fjall durability under corrupt snapshots
- Documentation updates to `velvet-ballistics-MASTER.md` describing the contract

**Out of scope:**
- Production code changes (no fallback to prior snapshots needed — fail-closed is already the correct behavior)
- Verus/Kani/Flux formal verification (existing `recovery_kani.rs` already proves `hydrate_run_frame` Err when snapshot.run != run_id)
- Workspace-level integration tests in `crates/workspace_tests` (the gap is in `crates/vb_storage`)

## Contract

### Preconditions
- A run has at least one durable snapshot stored via `put_snapshot(run, seq, slot_values, slot_taint)`
- Tail events may or may not exist after the snapshot

### Postconditions
- `events_for_run(run)` returns `Ok(events)` only if the snapshot is valid and all tail events are valid
- `events_for_run(run)` returns `Err(JournalError)` with a typed error if the snapshot is corrupt

### Invariants
- A corrupt latest snapshot **always** fails closed — no fallback to a prior snapshot
- Snapshot errors are detected **before** any tail events are replayed
- Error types are distinct and identifiable (not a generic "snapshot error")
- The RunSnapshot's slot taint markers are preserved in recovery state

### Error Taxonomy
| Corruption Type | Error Type | Detection Point |
|-----------------|------------|-----------------|
| Wrong MAGIC byte | `JournalError::BadMagic` | `decode_optional_with` magic check |
| Payload digest mismatch | `JournalError::PayloadDigestMismatch` | `validate_snapshot_read` payload validation |
| Corrupt Postcard bytes | `JournalError::PostcardDecodeFailed` | `postcard::from_bytes` |
| Snapshot.run != requested run | `JournalError::WrongRun` | `validate_snapshot_read` |
| Missing expected snapshot | `JournalError::UnexpectedEof` | `events_for_run_bounded` |
| Tail event sequence gap | `JournalError::SequenceGap` | `validate_replay_sequence` |
| Snapshot sequence doesn't match | `JournalError::ReplayEnvelopeSequenceMismatch` | `validate_snapshot_read` |

## EARS Requirements

### Ubiquitous
- THE SYSTEM SHALL detect corrupt latest snapshots and fail closed with a typed JournalError.
- THE SYSTEM SHALL NOT fall back to a prior snapshot when the latest durable snapshot is corrupt.
- THE SYSTEM SHALL preserve slot taint markers in recovery state for taint diagnostics.

### Event-Driven
- WHEN the latest durable snapshot's MAGIC byte is wrong
  - THEN THE SYSTEM SHALL return JournalError::BadMagic
- WHEN the latest durable snapshot's payload digest is invalid
  - THEN THE SYSTEM SHALL return JournalError::PayloadDigestMismatch
- WHEN the latest durable snapshot's Postcard bytes are corrupt
  - THEN THE SYSTEM SHALL return JournalError::PostcardDecodeFailed
- WHEN the latest durable snapshot belongs to a different run
  - THEN THE SYSTEM SHALL return JournalError::WrongRun
- WHEN the latest durable snapshot is missing from storage
  - THEN THE SYSTEM SHALL return JournalError::UnexpectedEof
- WHEN the first tail event after a snapshot has the wrong sequence number
  - THEN THE SYSTEM SHALL return JournalError::SequenceGap

### State-Driven
- WHILE recovering from a snapshot+tail
  - THE SYSTEM SHALL validate the snapshot before reading any tail events

### Unwanted
- IF the latest snapshot is corrupt
  - THE SYSTEM SHALL NOT return events from a prior snapshot
  - THE SYSTEM SHALL NOT replay tail events starting at seq 0
- IF slot taint markers exist in the corrupt snapshot
  - THE SYSTEM SHALL NOT discard taint diagnostics
- IF the corruption is undetectable (no CRC failure, no decode failure)
  - THE SYSTEM SHALL fail closed at the next validation point

## Test Plan

### Unit Tests (crates/vb_storage/src/journal/tests/snapshot_tail_replay_and_boundaries.rs)

Add comprehensive unit tests covering each error type:

1. `events_for_run_bad_magic_in_snapshot` — write snapshot, corrupt MAGIC byte, verify BadMagic
2. `events_for_run_payload_digest_mismatch` — write snapshot, corrupt payload, verify PayloadDigestMismatch
3. `events_for_run_postcard_decode_failure` — write snapshot with corrupt payload, verify PostcardDecodeFailed
4. `events_for_run_wrong_run_in_snapshot` — write snapshot for different run, verify WrongRun
5. `events_for_run_missing_snapshot` — set latest_durable_snapshot_seq but no snapshot, verify UnexpectedEof
6. `events_for_run_sequence_gap_after_corrupt_snapshot` — corrupt snapshot + valid tail, verify error occurs before tail replay

### Given/When/Then BDD Tests (new file: crates/vb_storage/src/journal/tests/snapshot_corrupt_bdd_tests.rs)

```
Given a run with one durable snapshot at seq 2
When the snapshot's MAGIC byte is corrupted
Then events_for_run returns Err(JournalError::BadMagic)
And no events are returned from the run
```

```
Given a run with a durable snapshot and tail events
When the snapshot's payload is tampered with
Then events_for_run returns Err(JournalError::PayloadDigestMismatch)
And the tail events are never read
```

```
Given a run with a durable snapshot
When the snapshot belongs to a different run ID
Then events_for_run returns Err(JournalError::WrongRun)
```

```
Given a run with a durable snapshot at seq 5
When the snapshot is removed but latest_durable_snapshot_seq still points to it
Then events_for_run returns Err(JournalError::UnexpectedEof)
```

### Property Tests (new file: crates/vb_storage/tests/snapshot_corruption_property_tests.rs)

Use proptest to verify corruption properties:
- Random byte corruption at any position in snapshot → always fails closed
- Snapshot with random slot taint values → taint is propagated in recovery state
- Corrupt snapshot + varying tail event counts → always fails at snapshot validation

### Persist/Reopen/Crash-Simulation Tests (crates/vb_storage/src/journal/tests/snapshot_tail_replay_and_boundaries.rs)

Add tests that persist a corrupt snapshot, reopen the database, and verify the error is still detected (proving Fjall durability):

```
Given a run with a snapshot persisted to Fjall
When the snapshot's MAGIC byte is corrupted on disk
And the database is reopened
Then events_for_run returns Err(JournalError::BadMagic)
```

This proves the error is detected at storage boundaries, not just in-memory validation.

## Phases

### Phase 1: Comprehensive Unit Tests for Error Taxonomy

**Files:** `crates/vb_storage/src/journal/tests/snapshot_tail_replay_and_boundaries.rs`

**Changes:**
- Add `events_for_run_bad_magic_in_snapshot` — write valid snapshot, then use `journal.database().insert()` to replace with corrupted MAGIC byte, assert `BadMagic`
- Add `events_for_run_postcard_decode_failure` — write corrupt payload that fails postcard decode, assert `PostcardDecodeFailed`
- Add `events_for_run_wrong_run_in_snapshot` — write snapshot with different run ID, assert `WrongRun`
- Add `events_for_run_sequence_gap_after_corrupt_snapshot` — corrupt snapshot + valid tail, verify error before tail replay

**Tests:** All new unit tests
**Verification:** `cargo test -p vb_storage --lib -- snapshot_tail_replay_and_boundaries --nocapture`

### Phase 2: Given/When/Then BDD-Style Scenario Tests

**Files:** `crates/vb_storage/src/journal/tests/snapshot_corrupt_bdd_tests.rs` (new)

**Changes:**
- Create new test module with BDD-style named tests
- Test scenarios:
  1. Corrupt MAGIC → BadMagic
  2. Payload digest mismatch → PayloadDigestMismatch
  3. Postcard decode failure → PostcardDecodeFailed
  4. Wrong run → WrongRun
  5. Missing snapshot → UnexpectedEof
  6. Sequence gap after corrupt snapshot → SequenceGap
  7. Slot taint preservation in recovery

**Tests:** All 7 scenario tests
**Verification:** `cargo test -p vb_storage --lib -- snapshot_corrupt_bdd_tests --nocapture`

### Phase 3: Property Tests for Corruption Behavior

**Files:** `crates/vb_storage/tests/snapshot_corruption_property_tests.rs` (new)

**Changes:**
- Use proptest with arbitrary corruption strategies
- Property 1: Any single-byte corruption in snapshot → fails closed with typed error
- Property 2: Snapshot with random slot taint → taint is propagated to recovery state
- Property 3: Corrupt snapshot + N tail events (N=0..10) → always fails at snapshot, never replays tail

**Tests:** 3 proptest properties
**Verification:** `cargo test -p vb_storage --test snapshot_corruption_property_tests --nocapture`

### Phase 4: Fjall Persist/Reopen/Crash-Simulation Tests

**Files:** `crates/vb_storage/src/journal/tests/snapshot_tail_replay_and_boundaries.rs`

**Changes:**
- Add `events_for_run_persists_corrupt_bad_magic_across_reopen`
- Add `events_for_run_persists_corrupt_payload_across_reopen`
- Each test: write corrupt snapshot → persist (SyncAll) → reopen database → assert same typed error

**Tests:** 2 persist/reopen tests
**Verification:** `cargo test -p vb_storage --lib -- snapshot_tail_replay_and_boundaries --nocapture`

### Phase 5: Update velvet-ballistics-MASTER.md

**Files:** `velvet-ballistics-MASTER.md`

**Changes:**
- Add section documenting the corrupt snapshot fail-closed contract
- Include error taxonomy table
- Reference the test suite

**Verification:** Manual review

## Acceptance Criteria

1. **All 6 error types have dedicated unit tests** → `cargo test -p vb_storage --lib -- snapshot_tail_replay_and_boundaries` passes
2. **All 7 BDD scenarios pass** → `cargo test -p vb_storage --lib -- snapshot_corrupt_bdd_tests` passes
3. **All 3 proptest properties pass** → `cargo test -p vb_storage --test snapshot_corruption_property_tests` passes
4. **Persist/reopen tests pass** → `cargo test -p vb_storage --lib -- snapshot_tail_replay_and_boundaries` passes
5. **No production code changes** → `git diff --name-only` shows only test and doc files
6. **moon ci passes** → `moon ci` passes with no new warnings

## Risks

- **Risk:** Existing snapshot corruption tests use same-handle writes. Adding persist/reopen tests requires different write patterns.
  - **Mitigation:** Use explicit `put_snapshot` with SyncAll durability before corrupting and reopening.

- **Risk:** Some corruption types may not be detectable (e.g., flipping two bits that cancel each other).
  - **Mitigation:** Accept this as an invariant — the tests prove detection at validation points, not cryptographically complete detection.

- **Risk:** WrongRun test requires a snapshot for a different run, which is a non-standard write.
  - **Mitigation:** Use `journal.put_snapshot(different_run, ...)` to write the snapshot, then request `events_for_run(original_run)`.

## Assumptions

- The current fail-closed behavior in `events_for_run_bounded` (lines 99-115 of `crates/vb_storage/src/journal/replay.rs`) is the intended contract. No production code change is needed.
- The RunSnapshot type's `taint` field is the correct place to test taint diagnostics. No separate "taint metadata" system exists.
- Fjall's durability guarantees (SyncAll persist mode) are sufficient for persist/reopen crash simulation. No need for actual process kill/restart.
- The existing `recovery_kani.rs` proofs cover the Verus/Kani verification needs for this contract; no new formal proofs are required.
- `put_snapshot` with `PersistMode::SyncAll` is the correct way to ensure durability before corrupting and reopening.

## Open Questions

None — all design decisions are resolved based on codebase inspection.
