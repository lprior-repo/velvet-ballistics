# Plan: Define immutable source symbol and named-secret metadata boundary

**Bead:** vb-8eocj.4.1 "Define immutable source symbol and named-secret metadata boundary"
**Work item:** a82cad3f-9437-4338-820a-8e2cb2467738
**Type:** P1 task (first bounded metadata slice for F1)

## Summary

This bead defines the domain boundary for immutable source symbol payloads and opaque
named-secret requirements. The `WorkflowSourceMetadata` type in `vb_core/src/workflow/source_metadata.rs`
already exists with validation, error types, wire format, and tests. This bead formalizes
the boundary as a domain artifact: contract documentation, test plan, and a migration
manifest for future WorkflowParts integration.

**Key constraint:** this is the FIRST bounded metadata slice. No runtime storage, no
schema changes, no new serialized fields, no workflow/mod hook. Only domain types,
validation, and documentation.

## Scope

### In scope
- Domain types in `vb_core/src/workflow/source_metadata.rs`: `WorkflowSourceMetadata`,
  `CompiledSecretRequirement`, `SourceMetadataError`
- Validation: symbol count, symbol byte size, duplicate detection, requirement ordering
- Secret requirement metadata: presence-only, opaque named bindings
- Contract documentation (preconditions, postconditions, invariants, error taxonomy)
- Test plan with unit, Given/When/Then, and property tests
- Migration manifest for future WorkflowParts constructor/decode/persistence integration

### Out of scope
- WorkflowParts constructor integration (future bead)
- New serialized fields in workflow/mod.rs or workflow_parts.rs
- Runtime storage, ValueStore integration, or journal migration
- Secret value resolution or environment variable reading
- Host-side secret injection
- Cross-layer integration

## Current State Analysis

The domain boundary already exists in production code:

- `WorkflowSourceMetadata` struct with immutable `Box<[Box<str>]>` symbols and
  `Box<[CompiledSecretRequirement]>` requirements
- `try_new()` validation with `SourceMetadataError` taxonomy
- `CompiledSecretRequirement` with `alias()`, `requirement()`, and optional `slot()`
- `secrets.rs` with slot validation and runtime root validation
- `prefix.rs` with ValueStore arena prefix seeding
- `wire.rs` with `MetadataWire` serialization
- `resources.rs` with resource contract validation
- Comprehensive test suite in `tests.rs` (12 tests)

The 4096-byte per-symbol bound and 1,000,000 count bound match the master specification.

## Domain Model

```text
WorkflowSourceMetadata {
    symbols: Box<[Box<str>]>        // immutable, deterministic order, no duplicates
    secret_requirements: Box<[CompiledSecretRequirement]>  // presence-only declarations
    symbols_count: u32             // derived from payload length
    symbol_bytes: u64             // derived from aggregate UTF-8 bytes
}

CompiledSecretRequirement {
    alias: SymbolId                 // source-level mapping key (e.g., "token")
    requirement: SymbolId           // declared requirement name (e.g., "TOKEN")
    slot: Option<SlotIdx>           // optional binding to immutable input root
}
```

**Invariants:**
1. Equal source text maps to exactly one `SymbolId` (no duplicate payloads)
2. Symbol payloads are immutable after `try_new()` succeeds
3. `symbols_count` always equals the actual payload count
4. `symbol_bytes` always equals the aggregate UTF-8 byte total
5. Secret requirement aliases are strictly increasing
6. Per-symbol UTF-8 bytes ≤ 4,096
7. Symbol count ≤ 1,000,000
8. Secret requirement count ≤ symbol count (each requirement references a symbol)

## EARS Requirements

**Requirement 1 (Functional):** When the compiler emits source text for a workflow,
the resulting `WorkflowSourceMetadata` assigns each unique text payload exactly one
immutable `SymbolId`, and equal text always maps to the same identifier.

**Requirement 2 (Functional):** When a named secret is declared in workflow source,
the metadata records an opaque `CompiledSecretRequirement` with its source-level alias
and declared requirement name, without retaining or resolving the secret value.

**Requirement 3 (Boundedness):** When any single symbol payload exceeds 4,096 UTF-8
bytes, `try_new()` returns `SourceMetadataError::SymbolTooLong` and the metadata is
not created.

**Requirement 4 (Boundedness):** When the total symbol count exceeds 1,000,000,
`try_new()` returns `SourceMetadataError::TooManySymbols` and the metadata is not
created.

**Requirement 5 (Identity):** When two distinct identifiers are assigned payloads
with identical UTF-8 bytes, `try_new()` returns
`SourceMetadataError::DuplicateSymbol` identifying both identifiers.

**Requirement 6 (Ordering):** When secret requirements are provided, their aliases
must be in strictly increasing order; otherwise `try_new()` returns
`SourceMetadataError::RequirementsNotStrictlyOrdered`.

**Requirement 7 (Wanted behaviour):** When a secret requirement references a slot,
the slot validation confirms the slot is read-only (not written by any node) and
carries the expected secret taint and default value constraint.

**Requirement 8 (Unwanted behaviour):** The metadata does NOT resolve secret values,
read environment variables, or carry any raw secret bytes — only opaque symbol
identifiers for the presence-only declarations.

## Files to Change

| File | Change |
|------|--------|
| `vb_core/src/workflow/source_metadata.rs` | No code changes (domain types already correct) |
| `vb_core/src/workflow/source_metadata/tests.rs` | No test changes (coverage already complete) |
| `contracts/vb-8eocj.4.1/contract.md` | NEW: formal contract documentation |
| `contracts/vb-8eocj.4.1/test-plan.md` | NEW: behavior test plan |
| `contracts/vb-8eocj.4.1/migration-manifest.md` | NEW: WorkflowParts integration manifest |

## Test Plan

### Unit Tests (existing)

| Test | Invariant |
|------|-----------|
| `empty_metadata_has_no_identifiers` | Empty metadata has count 0, bytes 0 |
| `identifier_order_and_exact_bytes_are_preserved` | Deterministic order, exact byte counting |
| `declared_count_must_match_payload` | SymbolCountMismatch error |
| `duplicate_payloads_report_first_and_duplicate` | DuplicateSymbol error |
| `symbol_limit_counts_utf8_bytes` | SymbolTooLong at 4,097 bytes |
| `no_one_mib_aggregate_ceiling` | No aggregate byte cap |
| `symbol_count_boundary` | TooManySymbols at 1,000,001 |
| `oversize_rejects_before_duplicate_check` | Count checked before identity |
| `source_alias_and_requirement_target_retained` | Both symbol IDs retained in requirement |
| `bound_secret_slot_validates_roots` | Runtime root validation |
| `runtime_roots_must_cover_bound_secret_slots` | Complete restoration |
| `secret_slot_write_detection` | Write detection on bound slot |

### Given/When/Then Scenarios

**Scenario 1: Duplicate text deduplication**
- Given a compiler emitting symbols ["hello", "hello", "world"]
- When `WorkflowSourceMetadata::try_new()` is called
- Then identifiers are assigned [0, 0, 1] with payloads ["hello", "world"]

**Scenario 2: Oversize symbol rejection**
- Given a symbol payload of 4,097 UTF-8 bytes
- When `try_new()` is called
- Then `SourceMetadataError::SymbolTooLong` is returned

**Scenario 3: Secret requirement with slot**
- Given a secret requirement `token: TOKEN` with slot S
- When slot validation runs against workflow parts
- Then S must be read-only, carry `secretness: true`, and have default_cold Text = "TOKEN"

**Scenario 4: Unwanted — raw secret bytes in metadata**
- Given any secret declaration
- When metadata is serialized
- Then only the symbol ID is present, never the secret value

## Acceptance Criteria

| # | Criterion | Test/Command |
|---|-----------|--------------|
| 1 | All existing source_metadata tests pass | `cargo test -p vb_core -- source_metadata` |
| 2 | Contract document exists and is complete | `test -f contracts/vb-8eocj.4.1/contract.md` |
| 3 | Test plan document exists and is complete | `test -f contracts/vb-8eocj.4.1/test-plan.md` |
| 4 | Migration manifest exists | `test -f contracts/vb-8eocj.4.1/migration-manifest.md` |
| 5 | No WorkflowParts integration introduced | `grep -q "source_metadata" crates/vb_core/src/workflow_parts.rs` returns false (or unchanged) |
| 6 | No new workflow/mod.rs changes | `git diff HEAD~1 -- crates/vb_core/src/workflow/mod.rs` is empty |

## Phased Tasks

### Phase 1: Verify existing domain types are correct (atomic)
- Review `WorkflowSourceMetadata` struct definition
- Review `CompiledSecretRequirement` struct definition
- Review `SourceMetadataError` enum
- Confirm validation logic in `try_new()`
- Confirm all invariants documented in module docstring
- **Acceptance:** `cargo check -p vb_core` passes

### Phase 2: Write contract documentation (atomic)
- Create `contracts/vb-8eocj.4.1/contract.md`
- Document ubiquitous language, value objects, error taxonomy, workflows
- Document preconditions, postconditions, invariants
- **Acceptance:** File exists and covers all required sections

### Phase 3: Write test plan documentation (atomic)
- Create `contracts/vb-8eocj.4.1/test-plan.md`
- List existing behavior tests
- Add Given/When/Then scenarios for untested edge cases
- Add property test suggestions
- **Acceptance:** File exists and covers unit, scenario, and property tests

### Phase 4: Write WorkflowParts migration manifest (atomic)
- Create `contracts/vb-8eocj.4.1/migration-manifest.md`
- Document current WorkflowParts fields that will carry source metadata
- Document the migration path for constructor, decode, and persistence
- List affected crates (vb_core, vb_compile, vb_runtime, vb_execute)
- **Acceptance:** File exists and documents the integration path

### Phase 5: Run verification test fleet (atomic)
- Run `cargo test -p vb_core -- source_metadata`
- Run workspace source lint: `cargo moon source -w`
- **Acceptance:** All tests pass, lint is clean

## Risks and Assumptions

**Assumptions:**
1. The existing domain types are complete and correct — this bead formalizes
   rather than changes them
2. The 4096-byte and 1,000,000-count bounds match the master specification
3. Future beads will handle WorkflowParts integration

**Risks:**
1. If `try_new()` is called from code paths not currently visible, the
   migration manifest may miss integration points
2. The boundary may need refinement as runtime integration is developed

**Mitigations:**
- Explicitly list all current call sites in the migration manifest
- Note that the manifest is a draft requiring review before integration

## Verification Commands

```bash
# Domain types compile
cargo check -p vb_core

# Existing tests pass
cargo test -p vb_core -- source_metadata

# Source lint is clean
cargo moon source -w

# Documents exist
test -f contracts/vb-8eocj.4.1/contract.md
test -f contracts/vb-8eocj.4.1/test-plan.md
test -f contracts/vb-8eocj.4.1/migration-manifest.md
```
