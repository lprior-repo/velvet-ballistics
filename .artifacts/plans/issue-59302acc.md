# Plan: vb-tlcyv — Storage: add explicit strict batch atomicity tests

## Repository
lprior-repo/velvet-ballistics

## Goal
Add behavior tests that prove the strict batch commit path (`JournalWriteBatch::strict().commit()`) provides all-or-none durability: either all events in a batch become durable and reopen-visible, or on commit failure none of them are visible. This closes the 20-agent audit finding that strict batch atomicity lacks explicit behavior tests for reopen visibility and partial-record absence after failure.

## Scope

**In scope:**
- Behavior tests in `crates/vb_storage/src/batch/t_strict.rs` (existing strict batch test module)
- Tests exercising `append_strict_batch` (multi-event strict batch)
- Tests proving reopen-visible atomicity: commit N events, close/reopen journal, all N visible
- Tests proving no partial records: inject commit failure mid-batch, verify zero events visible
- Tests proving strict durability barrier via `PersistMode::SyncAll`

**Out of scope:**
- Implementation changes to batch commit logic
- Proof artifacts (Verus, Kani, Flux)
- Fuzzing
- Runtime-level tests in `crates/vb_runtime/`

## Contract

### Domain Model

**Entities:**
- `JournalWriteBatch`: atomic cross-keyspace write batch backed by Fjall `OwnedWriteBatch`
- `FjallJournal`: persistent journal with events keyspace and strict durability barrier
- `JournalEvent`: immutable event with `(run_id, seq)` key

**Typestates:**
- `JournalWriteBatch` states: `Open` (accepting events) → `Committed` (durable) or `Aborted` (no changes)
- Batch transitions: `new()` → `append_event()`* → `strict()` → `commit()` → `Committed`/`Aborted`

### Preconditions
- Journal opened at a unique temporary path
- Events have valid `(run_id, seq)` keys with no duplicates
- Fault injection hook `fail_next_batch_commit_for_test()` is available for failure-path testing

### Postconditions
- On `strict().commit()` success: all events durable and reopen-visible
- On `strict().commit()` failure: no events from the batch visible (same-batch duplicate guard prevents silent overwrite)

### Invariants
- I1: `JournalWriteBatch` is `!Send + !Sync` (no thread-boundary crossing)
- I2: Same-batch duplicate keys rejected before Fjall can collapse them
- I3: `strict()` sets `PersistMode::SyncAll` durability before commit
- I4: Failed `commit()` on aborted batch returns `JournalError::BatchAborted`
- I5: No event staged by a batch is visible until the batch commits successfully

### Error Cases
- `JournalError::DuplicateEvent`: durable duplicate key detected
- `JournalError::DuplicateStagedKey`: same-batch duplicate key
- `JournalError::BatchAborted`: prior staging step aborted the batch
- `JournalError::Fjall(_)`: underlying Fjall batch commit failure (fault injection)
- `JournalError::StrictDurabilityFailed`: legacy `persist_strict()` path failure (not on batched path)

## EARS Requirements

### Event-Driven

**REQ-ED-1:** WHEN a strict batch commits successfully THEN all events in the batch are durable and reopen-visible.
- Test: `strict_batch_all_events_durable_after_commit`

**REQ-ED-2:** WHEN a strict batch commit fails due to an injected fault THEN no events from the batch are visible in the journal.
- Test: `strict_batch_commit_failure_leaves_no_partial_records`

**REQ-ED-3:** WHEN a strict batch is retried after a commit failure THEN the retry succeeds idempotently and the events become visible.
- Test: `strict_batch_retry_after_commit_failure_is_idempotent`

### State-Driven

**REQ-SD-1:** WHILE a batch is in the Open state THEN no staged events are visible to readers.
- Test: `staged_events_not_visible_before_commit`

**REQ-SD-2:** WHILE a batch is in the Aborted state THEN `commit()` returns `BatchAborted` and persists nothing.
- Test: `aborted_batch_commit_returns_batch_aborted`

### Optional

**REQ-OP-1:** IF a batch contains multiple events across different runs THEN all-or-none atomicity applies to the entire batch.
- Test: `strict_batch_across_multiple_runs_is_atomic`

### Unwanted

**REQ-UN-1:** IF a strict batch commit fails THEN the journal must NOT contain a partial set of the batch's events.
- Test: `strict_batch_failure_leaves_zero_events`

**REQ-UN-2:** IF a strict batch commits successfully THEN the journal must NOT lose any events from the batch on process restart.
- Test: `strict_batch_survives_process_reopen`

## Files to Change

| File | Change |
|------|--------|
| `crates/vb_storage/src/batch/t_strict.rs` | Add 7 new behavior tests for strict batch atomicity (see test plan) |

## Test Plan

### Trophy Allocation
- Unit tests: 7 tests in `crates/vb_storage/src/batch/t_strict.rs`
- Integration: 0 (these are the integration-level behavior tests themselves, using real Fjall storage)

### BDD Scenarios

#### Scenario 1: Strict batch commits all events durably
- **Given** a journal with zero events and a strict batch with 3 events
- **When** the batch commits successfully
- **Then** all 3 events are durable and visible after journal reopen
- **Test name:** `strict_batch_all_events_durable_after_commit`

#### Scenario 2: Strict batch failure leaves no partial records
- **Given** a journal with zero events, a strict batch with 3 events, and an injected commit fault
- **When** the batch commit is attempted
- **Then** the commit returns `Err(JournalError::Fjall(_))` and zero events are visible
- **Test name:** `strict_batch_commit_failure_leaves_no_partial_records`

#### Scenario 3: Strict batch retry after failure is idempotent
- **Given** a journal where a strict batch failed to commit
- **When** the same events are re-staged and committed
- **Then** the retry succeeds and all events become visible
- **Test name:** `strict_batch_retry_after_commit_failure_is_idempotent`

#### Scenario 4: Staged events not visible before commit
- **Given** a journal with a batch that has staged 2 events but not yet committed
- **When** `events_for_run` is called for those runs
- **Then** zero events are returned
- **Test name:** `staged_events_not_visible_before_commit`

#### Scenario 5: Aborted batch commit returns BatchAborted
- **Given** a batch that has been aborted (e.g., via a failed `append_event`)
- **When** `commit()` is called
- **Then** `Err(JournalError::BatchAborted)` is returned and no events are persisted
- **Test name:** `aborted_batch_commit_returns_batch_aborted`

#### Scenario 6: Strict batch across multiple runs is atomic
- **Given** a strict batch containing events for 3 different run IDs
- **When** the batch commits successfully
- **Then** all runs have their events visible after reopen
- **Test name:** `strict_batch_across_multiple_runs_is_atomic`

#### Scenario 7: Strict batch survives process reopen
- **Given** a strict batch that committed 5 events
- **When** the journal is closed and reopened at the same path
- **Then** all 5 events are still visible and durable
- **Test name:** `strict_batch_survives_process_reopen`

### Proptest Invariants
None — this bead focuses on deterministic behavior tests, not property-based invariants.

### Fuzz Targets
None — this bead focuses on batch atomicity behavior, not parsing boundaries.

### Kani Harnesses
None — this bead focuses on integration behavior, not formal proof.

### Mutation Checkpoints
All 7 tests must catch relevant mutations in batch commit logic (e.g., removing `strict()` call, skipping durability barrier, failing to abort on error).

### Combinatorial Coverage Matrix

| Scenario | Input Class | Expected Output | Test |
|----------|-------------|-----------------|------|
| Happy: multi-event strict commit | 3 valid events | All 3 durable after reopen | `strict_batch_all_events_durable_after_commit` |
| Failure: injected commit fault | 3 events + fault | Err(Fjall), 0 visible | `strict_batch_commit_failure_leaves_no_partial_records` |
| Retry after failure | 3 events, re-staged | Ok, all visible | `strict_batch_retry_after_commit_failure_is_idempotent` |
| Uncommitted visibility | 2 staged, not committed | 0 visible | `staged_events_not_visible_before_commit` |
| Aborted batch | Batch with failed append | Err(BatchAborted) | `aborted_batch_commit_returns_batch_aborted` |
| Cross-run atomicity | Events for 3 runs | All runs have events | `strict_batch_across_multiple_runs_is_atomic` |
| Reopen durability | 5 events committed | All 5 after reopen | `strict_batch_survives_process_reopen` |

## Acceptance Criteria

| # | Criterion | Mapped Test/Command |
|---|-----------|---------------------|
| 1 | Multi-event strict batch commits all events durably | `strict_batch_all_events_durable_after_commit` |
| 2 | Failed strict batch commit leaves no partial records | `strict_batch_commit_failure_leaves_no_partial_records` |
| 3 | Strict batch retry after failure is idempotent | `strict_batch_retry_after_commit_failure_is_idempotent` |
| 4 | Staged events not visible before commit | `staged_events_not_visible_before_commit` |
| 5 | Aborted batch commit returns BatchAborted | `aborted_batch_commit_returns_batch_aborted` |
| 6 | Strict batch across multiple runs is atomic | `strict_batch_across_multiple_runs_is_atomic` |
| 7 | Strict batch survives process reopen | `strict_batch_survives_process_reopen` |
| 8 | All new tests pass | `cargo test -p vb_storage --lib batch::tests::t_strict` |
| 9 | Existing batch tests still pass | `cargo test -p vb_storage --lib batch` |
| 10 | Clippy passes | `cargo clippy -p vb_storage --lib --tests -- -D warnings` |

## Risks and Assumptions

### Risks
- **Fault injection hook behavior:** The `fail_next_batch_commit_for_test()` hook is designed for single-event `append_strict` path. It may not work as expected for multi-event batches. If it doesn't, we may need to use the same-batch duplicate key rejection path to trigger batch abort instead.
- **Test isolation:** Tests must use unique temp directories to avoid Fjall's exclusive file lock contention.

### Assumptions
- The `JournalWriteBatch` implementation already provides all-or-none atomicity via `OwnedWriteBatch::commit()` — these tests verify, not fix, that behavior.
- The existing test infrastructure (`temp_journal()`, `make_event()`, `make_run_header()`) is sufficient for these tests.
- `PersistMode::SyncAll` provides sufficient durability for the durability tests (we're testing the semantic barrier, not the OS-level fsync behavior).
- The same-batch duplicate key check (invariant I2) is the primary mechanism for detecting partial-batch visibility on failure — if a commit fails, the events were never staged into Fjall's durable store, so a retry can re-stage them without duplicate detection.

## Phased Tasks

### Phase 1: Write and run strict batch atomicity tests

**Changes:**
- Add 7 new tests to `crates/vb_storage/src/batch/t_strict.rs`:
  - `strict_batch_all_events_durable_after_commit`
  - `strict_batch_commit_failure_leaves_no_partial_records`
  - `strict_batch_retry_after_commit_failure_is_idempotent`
  - `staged_events_not_visible_before_commit`
  - `aborted_batch_commit_returns_batch_aborted`
  - `strict_batch_across_multiple_runs_is_atomic`
  - `strict_batch_survives_process_reopen`

**Verification:**
```bash
cargo test -p vb_storage --lib batch::tests::t_strict
cargo test -p vb_storage --lib batch
cargo clippy -p vb_storage --lib --tests -- -D warnings
```

**Acceptance:** All new tests pass; all existing batch tests pass; clippy passes.

## Open Questions
None — all design decisions resolved based on codebase patterns and bead requirements.