# Plan: vb-3e6je — Verify declared Fjall keyspaces and profile options

## Repository
`lprior-repo/velvet-ballistics`

## Goal
Add focused regression tests that fail when the production Fjall keyspace declaration changes unexpectedly or a keyspace is assigned the wrong tuning profile, and that verify Hot, Cold, and Blob options against their documented settings. The tests must exercise the actual `FjallJournal::open` declaration path and effective options, not merely keyspace counts, enum identities, or successful construction. Preserve existing storage behavior and durability guarantees.

## Scope
- In scope: `crates/vb_storage/src/journal/core.rs`, `crates/vb_storage/src/types.rs`, and focused tests in `crates/vb_storage/src/tests/keys_and_records.rs` and/or `crates/vb_storage/src/type_tests.rs`.
- Out of scope: changing production keyspace names, profile assignments, durability semantics, runtime journal behavior, or broad documentation redesign. Update `docs/fjall-storage.md` only if needed to accurately state the full current declaration/profile contract.

## Phases

### 1. Establish precise expected declaration and profile contract
- Compare `FjallJournal::open` (currently declares 12 keyspaces) and `declared_keyspaces()` with `constants.rs`, `KeyspaceProfile` documentation, `docs/fjall-storage.md`, and the authoritative storage contract in `velvet-ballistics-MASTER.md`.
- Encode the intended exact set of 12 names, including the newer `run_inputs`, `emergency_deny`, and `artifact_acceptance` entries absent from the short target list in `docs/fjall-storage.md`.
- Verify assignments from the current implementation: Hot for `run_header`, `run_event`, `index_status`, `index_workflow`, `index_action`, `emergency_deny`, `artifact_acceptance`; Cold for `workflow_source`, `compiled_ir`, `run_inputs`, `run_snapshot`; Blob for `blob`.
- Verify: inspect production declaration and constants together; note any documentation mismatch for phase 2.

### 2. Add focused tests for exact keyspaces and profile behavior
- Replace or strengthen count-only keyspace assertions in `crates/vb_storage/src/tests/keys_and_records.rs` and `crates/vb_storage/src/journal/tests/isolation_ordering_and_duplicates.rs` so tests assert the exact declared names and prove the opened keyspaces correspond to them, rather than only asserting length 12.
- Add a test-level mapping of each declared keyspace to its expected profile and prove it matches the profile actually passed by `FjallJournal::open`. Prefer a small internal test seam or refactoring the declaration into one shared private table if necessary to prevent a test-only mapping from drifting independently of production. Keep any production refactor minimal and behavior-preserving.
- Strengthen profile option tests in `crates/vb_storage/src/type_tests.rs` and/or `keys_and_records.rs` to inspect effective Fjall options: Hot Bloom filter at 10 bits/key and point-read-hit expectation false; Cold KV separation threshold 4096; Blob threshold 1024. Use supported Fjall APIs or open keyspaces and inspect their effective configuration; do not settle for enum discriminants, non-equality, or construction success.
- Update `docs/fjall-storage.md` only if needed to make its declaration list and profile assignments consistent with actual production behavior.
- Verify: tests fail under deliberate local mutations to one expected name, one profile assignment, and each profile option, then pass with production values restored. Do not leave mutations in the change.

### 3. Run focused storage verification and review
- Run `cargo test -p vb_storage` (or the repository's documented narrower test command if package test setup requires it), then `cargo clippy -p vb_storage --all-targets -- -D warnings` if supported by the workspace configuration.
- Review the final diff and search for remaining tests that only assert declared keyspace count or merely construct profile options in the affected test area.
- Preserve raw command output for every verification gate; do not claim a gate passed if it failed, timed out, was skipped, or produced no evidence.

## Risks
- Fjall may not expose direct getters for option internals. First inspect the pinned dependency's public API; if direct inspection is impossible, use a minimal production-owned configuration representation or a test seam that asserts exact construction inputs, rather than inventing an indirect weak oracle.
- A duplicated expected mapping can drift. Tie production keyspace creation and introspection to a shared private declaration where practical, while keeping independent expected test constants to catch unintended contract changes.
- `docs/fjall-storage.md` and older tests are incomplete relative to current production declarations; preserve actual current behavior unless authoritative contracts demonstrate a defect.
- Avoid changing persistence/sync behavior. These tests verify declared names and tuning options, not a new durability claim.

## Assumptions
- Checkout identity is confirmed: this session's checkout root and `jj root` are both `/home/lewis/src/isoloated/scarlett/0c1a5d77-2126-4b0a-be3b-b3691a2e0d60/velvet-ballistics`; origin identifies `lprior-repo/velvet-ballistics`.
- Current implementation declares 12 keyspaces, with the exact names and mappings listed in Phase 1. Existing assertions check only count/open success and profile tests rely on enum differences or option construction, so they can miss incorrect names, assignments, and tuning values.
- `git log` for touched storage files contains only the grafted baseline commit in this checkout, so there is no relevant local file history to guide an alternative implementation.
- Prefer focused tests plus the smallest internal seam/refactor required for robust inspection; do not add dependencies or alter storage contracts.
- Strict durability evidence (persist/reopen/crash equivalence) is not part of this keyspace/profile verification task; do not broaden scope to claim or re-test crash guarantees.

## Open questions
None.
