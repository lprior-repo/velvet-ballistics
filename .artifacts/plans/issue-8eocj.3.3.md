# Plan: Reject Foreign Writes to Owning Repeat Counters (vb-8eocj.3.3)

## Summary

The Repeat counter ownership validation is implemented and 19 focused tests pass. The fix is in main. This bead is reopened because the acceptance criteria require two remaining deliverables:

1. **Canonical source reachability proof**: Demonstrate that the malformed IR (foreign writes to owning Repeat counters) is not reachable from canonical source programs — i.e., it can only be produced by manual IR mutation.
2. **Independent CODE/TEST closure**: Complete the pending black-hat code and test suite review with approval.

## Context

The fix adds typed cold validation in `crates/vb_core/src/workflow/repeat_counter_ownership.rs`:
- `identify_counter_owners`: collects RepeatStart output slots, errors if two owners share a slot
- `validate_slot_ownership`: for each counter slot, ensures only the owner (RepeatStart) and its paired RepeatCheck can touch the slot (and only via legitimate paths, not error slots)
- `writes_slot`: determines if a node writes to a slot via output, error routing, or kind-specific slot access

The validation is wired into `CompiledWorkflow::try_from_parts` and runs at construction time.

## EARS Requirements

- **REQ-1 (Shall)**: If a CompiledWorkflow is constructed from parts where any node other than the owning RepeatStart or its paired RepeatCheck writes to the counter slot, construction shall fail with RepeatCounterForeignWrite.
- **REQ-2 (Shall)**: If the owning RepeatStart routes its error to its own counter slot, construction shall fail with RepeatCounterForeignWrite.
- **REQ-3 (Shall)**: If the paired RepeatCheck routes its error to the counter slot, construction shall fail with RepeatCounterForeignWrite.
- **REQ-4 (Shall)**: If two RepeatStart nodes write to the same counter slot, construction shall fail with RepeatCounterForeignWrite.
- **REQ-5 (Shall not)**: A canonical source program that declares a valid Repeat with a unique counter slot shall not produce a RepeatCounterForeignWrite error at construction time.

## Contract

**Preconditions**:
- `parts.nodes` contains CompiledNode instances with assigned IDs
- Slot indices are valid within the workflow's slot space
- Node kinds and routing are well-formed per prior validation gates

**Postconditions (success)**:
- Every Repeat counter slot has exactly one owner (RepeatStart)
- No foreign node writes to any Repeat counter slot
- The owning RepeatStart does not error-route to its own counter slot
- The paired RepeatCheck does not error-route to the counter slot

**Postconditions (failure)**:
- `RepeatCounterForeignWrite { owner, writer, slot }` error with the offending node ID and slot

**Invariants**:
- A counter slot is owned by at most one RepeatStart node
- The compiler invariant: canonical source programs never produce foreign counter writes (proven separately)

## Files to Change

| File | Change |
|------|--------|
| `docs/canonical-reachability/repeat-counter-ownership.md` | New: formal reachability proof |
| `.beads/vb-8eocj.3.3/evidence/code-review.md` | New: code review artifact |
| `.beads/vb-8eocj.3.3/evidence/test-review.md` | New: test review artifact |

No implementation code changes are expected — the fix is already in main. This plan focuses on the proof and closure artifacts.

## Test Plan

**Unit Tests (existing, verify they still pass)**:
- `repeat_max1_executes_once`: execution regression — counter works correctly
- `repeat_max3_executes_three_times`: execution regression — counter works correctly
- Malformed-IR constructor tests: 16 tests covering all implicit writer arms

**Given/When/Then Scenarios**:
- Given a workflow where a foreign node writes to a Repeat counter slot, when constructed, then it fails with RepeatCounterForeignWrite
- Given a workflow where the owner error-routes to its counter slot, when constructed, then it fails with RepeatCounterForeignWrite
- Given a valid Repeat with unique counter slot, when constructed, then it succeeds

**Property Tests** (if applicable):
- For all pairs of distinct nodes A and B, if A owns a counter slot and B is not the paired check, B cannot write to that slot in valid IR

## Acceptance Criteria

1. **Proof document complete**: `docs/canonical-reachability/repeat-counter-ownership.md` exists and proves no canonical source program can produce foreign counter writes. Mapped to: Phase 1 task.
2. **Code review approved**: Black-hat code review of `repeat_counter_ownership.rs` and related files completed with explicit approval. Mapped to: Phase 2 task.
3. **Test suite approved**: Black-hat test suite review completed with explicit approval. Mapped to: Phase 3 task.
4. **All existing tests pass**: `cargo test --test vb_f1_repeat_counter_ownership` passes all 19 tests. Mapped to: verification command.

## Phased Tasks

### Phase 1: Canonical Source Reachability Proof
**Goal**: Prove malformed IR is unreachable from canonical source.

**Steps**:
1. Analyze `lower_canonical_repeat` and `SlotCompiler::allocate_slot()` to establish uniqueness invariant
2. Write formal proof in `docs/canonical-reachability/repeat-counter-ownership.md`
3. Cross-reference compiler source with annotations

**Verification**: Black-hat review of proof for logical gaps.

### Phase 2: Independent CODE Review
**Goal**: Complete black-hat code review.

**Steps**:
1. Review `repeat_counter_ownership.rs` for correctness and edge cases
2. Review wiring in `validate.rs` and `mod.rs`
3. Document findings and approval in `.beads/vb-8eocj.3.3/evidence/code-review.md`

**Verification**: Review document complete with explicit approval.

### Phase 3: Independent TEST Review
**Goal**: Complete black-hat test suite review.

**Steps**:
1. Review all 19 tests for coverage
2. Verify malformed-IR tests cover all implicit writer arms
3. Document findings and approval in `.beads/vb-8eocj.3.3/evidence/test-review.md`

**Verification**: Test review document complete with explicit approval.

## Risks and Assumptions

**Assumptions**:
- The fix is complete and correct as implemented in main
- The compiler invariant (unique slot allocation) holds
- The existing 19 tests are sufficient for the implementation

**Risks**:
- Proof may reveal a compiler path that violates the invariant
- Test review may identify missing coverage requiring new tests
- Code review may identify subtle edge cases

**Mitigation**: Update compiler/validation if proof reveals gaps; add tests if coverage is insufficient.

## Verification Commands

```bash
SCCACHE_DISABLE=1 cargo test --test vb_f1_repeat_counter_ownership
SCCACHE_DISABLE=1 cargo test -p vb_validate
SCCACHE_DISABLE=1 cargo test --test vb_runtime_f1
```
