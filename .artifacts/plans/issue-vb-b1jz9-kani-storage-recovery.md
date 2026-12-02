# Plan: Kani Bounded Storage Recovery and Hydration Harnesses

## Goal
Add Kani verification harnesses to cover four storage recovery error paths that are currently unverified by bounded model checking: digest mismatch, sequence gaps, dimension overflow, and pending action replay. This closes the coverage gaps identified in the 2026-06-30 20-agent formal verification audit.

## Scope
- Add five Kani harnesses to `crates/vb_storage/src/verification/kani/recovery_kani.rs`
- Verify the following `RecoveryError` variants via bounded model checking:
  - `CorruptSnapshot` (workflow source digest mismatch)
  - `CorruptSnapshot` (compiled IR digest mismatch)
  - `ReplayDivergence` (tail sequence gap)
  - `ReplayDivergence` (tail event run ID mismatch)
  - `FrameDimensionOverflow` (step dimension exceeds u16 max)
  - `NonIdempotentActionBlocked` (pending action replay)
- Strengthen the existing weak `hydrate_run_frame_postcond_ok` harness to assert the happy path result is `Ok`

## Contract

### Preconditions
- Snapshot run ID matches requested run ID
- Tail events belong to the same run
- Tail events are ordered after the snapshot sequence
- No owned continuation events in tail

### Postconditions
- `Ok(frame)`: Valid frame hydrated with correct dimensions, slots, and PC
- `Err(CorruptSnapshot)`: Snapshot metadata inconsistent (digest mismatch)
- `Err(ReplayDivergence)`: Tail events inconsistent with snapshot (gaps, run mismatch)
- `Err(FrameDimensionOverflow)`: Recovered dimensions exceed u16 representability
- `Err(NonIdempotentActionBlocked)`: Non-idempotent action pending in event history

### Invariants
- Digest mismatch is detected before any frame state is mutated
- Gaps are detected before any frame state is mutated
- Overflow is detected before any frame state is mutated
- Pending action blocking is detected before any frame state is mutated
- No unsafe, unwrap, expect, panic, unchecked indexing, casts, or arithmetic is introduced

### Error Cases
| Condition | Error |
|-----------|-------|
| Snapshot run != requested run | `CorruptSnapshot` |
| Snapshot workflow digest mismatch | `CorruptSnapshot` |
| Snapshot compiled IR digest mismatch | `CorruptSnapshot` |
| Tail event run mismatch | `ReplayDivergence` |
| Tail event seq not after snapshot | `ReplayDivergence` |
| Tail event seq gap | `ReplayDivergence` |
| Step dimension exceeds u16 | `FrameDimensionOverflow` |
| Slot dimension exceeds u16 | `FrameDimensionOverflow` |
| Non-idempotent action pending | `NonIdempotentActionBlocked` |
| Valid inputs | `Ok(frame)` |

## EARS Requirements

### Ubiquitous
- THE SYSTEM SHALL detect digest mismatches in snapshot metadata during recovery before mutating frame state.
- THE SYSTEM SHALL detect sequence gaps between snapshot and tail events before mutating frame state.
- THE SYSTEM SHALL detect dimension overflow before constructing a recovery frame.
- THE SYSTEM SHALL detect pending non-idempotent actions before constructing a recovery frame.
- THE SYSTEM SHALL preserve the master contract prohibition on unsafe, unwrap, expect, panic, unchecked indexing, unchecked casts, unchecked arithmetic, and ignored fallible results.

### Event-Driven
- Trigger: WHEN `hydrate_run_frame` is called with a digest-mismatched snapshot
  - Shall: return `Err(RecoveryError::CorruptSnapshot)` before any frame mutation.
- Trigger: WHEN `hydrate_run_frame` is called with a tail sequence gap
  - Shall: return `Err(RecoveryError::ReplayDivergence)` before any frame mutation.
- Trigger: WHEN `hydrate_run_frame` is called with dimensions exceeding u16
  - Shall: return `Err(RecoveryError::FrameDimensionOverflow)` before any frame mutation.
- Trigger: WHEN `hydrate_run_frame_from_events` is called with a pending non-idempotent action
  - Shall: return `Err(RecoveryError::NonIdempotentActionBlocked)` before any frame mutation.

### Unwanted
- Condition: IF a Kani harness uses symbolic values that bypass the invariant
  - Shall not: return `Ok` or panic
  - Because: A vacuous or panicking harness proves nothing.
- Condition: IF the harness depends on runtime YAML, JSON, or HTTP
  - Shall not: proceed
  - Because: Kani verification must be hermetic and bounded.

## Files to Change

### `crates/vb_storage/src/verification/kani/recovery_kani.rs`
- Add `hydrate_run_frame_digest_mismatch` proof: verify `CorruptSnapshot` for workflow source digest mismatch
- Add `hydrate_run_frame_compiled_ir_digest_mismatch` proof: verify `CorruptSnapshot` for compiled IR digest mismatch
- Add `hydrate_run_frame_seq_gap` proof: verify `ReplayDivergence` for tail sequence gap
- Add `hydrate_run_frame_tail_run_mismatch` proof: verify `ReplayDivergence` for tail event run ID mismatch
- Add `hydrate_run_frame_dimension_overflow` proof: verify `FrameDimensionOverflow` for step dimension overflow
- Add `hydrate_run_frame_pending_action` proof: verify `NonIdempotentActionBlocked` for pending non-idempotent action
- Strengthen `hydrate_run_frame_postcond_ok`: assert result is `Ok(frame)` for valid inputs

## Test Plan

### Happy Path
- Given a valid snapshot and matching tail events
- When `hydrate_run_frame` is called
- Then `Ok(frame)` is returned

### Error Paths

#### Digest Mismatch
- Given a snapshot with a mismatched workflow source digest
- When `hydrate_run_frame` is called
- Then `Err(CorruptSnapshot)` is returned

#### Compiled IR Digest Mismatch
- Given a snapshot with a mismatched compiled IR digest
- When `hydrate_run_frame` is called
- Then `Err(CorruptSnapshot)` is returned

#### Sequence Gap
- Given a snapshot at seq 10 and a tail event at seq 12
- When `hydrate_run_frame` is called
- Then `Err(ReplayDivergence)` with "gap detected" is returned

#### Tail Run Mismatch
- Given a snapshot for run A and a tail event for run B
- When `hydrate_run_frame` is called
- Then `Err(ReplayDivergence)` is returned

#### Dimension Overflow
- Given events with step index exceeding u16 max
- When `hydrate_run_frame` is called
- Then `Err(FrameDimensionOverflow)` is returned

#### Pending Action Replay
- Given events with a non-idempotent action started but not completed
- When `hydrate_run_frame_from_events` is called
- Then `Err(NonIdempotentActionBlocked)` is returned

## Phased Tasks

### Phase 1: Digest Mismatch Harnesses
**Task 1.1:** Add `hydrate_run_frame_digest_mismatch` proof
- Create a snapshot with a valid workflow source digest
- Create a mismatched snapshot with a different workflow source digest
- Call `hydrate_run_frame` with the mismatched snapshot
- Assert `result.is_err()` and the error is `CorruptSnapshot`
- Verification: `cargo kani --harness hydrate_run_frame_digest_mismatch`

**Task 1.2:** Add `hydrate_run_frame_compiled_ir_digest_mismatch` proof
- Create a snapshot with a valid compiled IR digest
- Create a mismatched snapshot with a different compiled IR digest
- Call `hydrate_run_frame` with the mismatched snapshot
- Assert `result.is_err()` and the error is `CorruptSnapshot`
- Verification: `cargo kani --harness hydrate_run_frame_compiled_ir_digest_mismatch`

### Phase 2: Gap Detection Harness
**Task 2.1:** Add `hydrate_run_frame_seq_gap` proof
- Create a snapshot at seq 10
- Create a tail event at seq 12 (skipping seq 11)
- Call `hydrate_run_frame` with the snapshot and tail
- Assert `result.is_err()` and the error is `ReplayDivergence`
- Verification: `cargo kani --harness hydrate_run_frame_seq_gap`

**Task 2.2:** Add `hydrate_run_frame_tail_run_mismatch` proof
- Create a snapshot for run A
- Create a tail event for run B
- Call `hydrate_run_frame` with the mismatched run events
- Assert `result.is_err()` and the error is `ReplayDivergence`
- Verification: `cargo kani --harness hydrate_run_frame_tail_run_mismatch`

### Phase 3: Overflow Detection Harness
**Task 3.1:** Add `hydrate_run_frame_dimension_overflow` proof
- Create events with step indices that would exceed u16 max
- Call `hydrate_run_frame` with the overflow-inducing events
- Assert `result.is_err()` and the error is `FrameDimensionOverflow`
- Verification: `cargo kani --harness hydrate_run_frame_dimension_overflow`

### Phase 4: Pending Action Replay Harness
**Task 4.1:** Add `hydrate_run_frame_pending_action` proof
- Create events with a non-idempotent action that was started but not completed
- Call `hydrate_run_frame_from_events` with the pending action events
- Assert `result.is_err()` and the error is `NonIdempotentActionBlocked`
- Verification: `cargo kani --harness hydrate_run_frame_pending_action`

### Phase 5: Happy Path Strengthening
**Task 5.1:** Strengthen `hydrate_run_frame_postcond_ok`
- Modify the existing harness to assert the result is `Ok(frame)`
- Assert the frame has the correct dimensions (step_count, slot_count)
- Verification: `cargo kani --harness hydrate_run_frame_postcond_ok`

## Acceptance Criteria

| Criterion | Verification Command |
|-----------|---------------------|
| Digest mismatch detected | `cargo kani --harness hydrate_run_frame_digest_mismatch` |
| Compiled IR digest mismatch detected | `cargo kani --harness hydrate_run_frame_compiled_ir_digest_mismatch` |
| Sequence gap detected | `cargo kani --harness hydrate_run_frame_seq_gap` |
| Tail run mismatch detected | `cargo kani --harness hydrate_run_frame_tail_run_mismatch` |
| Dimension overflow detected | `cargo kani --harness hydrate_run_frame_dimension_overflow` |
| Pending action blocked | `cargo kani --harness hydrate_run_frame_pending_action` |
| Happy path returns Ok | `cargo kani --harness hydrate_run_frame_postcond_ok` |
| All existing harnesses still pass | `cargo kani` (full suite) |
| No regression in recovery tests | `cargo test --package vb_storage` |

## Risks

1. **Digest mismatch detection may require specific snapshot fields**: The workflow source and compiled IR digest fields may not be exposed in the `RunSnapshot` struct. If so, we may need to use alternative verification approaches.
2. **Dimension overflow may require u16::MAX events**: Constructing events with step indices exceeding u16::MAX may not be possible if `StepIdx` uses u16 internally.
3. **Pending action replay may be complex**: The `NonIdempotentActionBlocked` error path may require specific event sequences that are hard to construct in a bounded model checking context.
4. **Kani unwind limits**: Some paths may require deeper unwind limits, which could significantly increase verification time.

## Assumptions

1. The `RunSnapshot` struct has fields for workflow source digest and compiled IR digest.
2. `StepIdx` and `SlotIdx` are u16-backed, enabling dimension overflow to be tested.
3. `NonIdempotentActionBlocked` can be triggered by constructing a specific event sequence.
4. All Kani harnesses will run within reasonable time and memory limits.