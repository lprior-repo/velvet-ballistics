# Contract: Immutable Source Symbol and Named-Secret Metadata Boundary

**Bead:** vb-8eocj.4.1 "Define immutable source symbol and named-secret metadata boundary"
**Type:** P1 task (first bounded metadata slice for F1)
**Status:** Accepted
**Last reviewed:** 2026-12-03

## Subject

The `WorkflowSourceMetadata` type in `crates/vb_core/src/workflow/source_metadata.rs`
and its associated validation, error taxonomy, secret requirement metadata, wire format,
and prefix seeding. This contract formalizes the domain boundary as an accepted
artifact for the F1 release's first bounded metadata slice.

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

## Type Definitions

| Type | Location | Purpose |
|------|----------|---------|
| `WorkflowSourceMetadata` | `vb_core/src/workflow/source_metadata.rs` | Core domain type holding source symbol and secret requirement metadata |
| `CompiledSecretRequirement` | `vb_core/src/workflow/source_metadata.rs` | Opaque named-secret presence-only requirement declaration |
| `SourceMetadataError` | `vb_core/src/workflow/source_metadata.rs` | Validation error taxonomy |

## Precondition

`WorkflowSourceMetadata::try_new(symbols, secret_requirements)` accepts:

1. A slice of string payloads representing source text symbols (may contain duplicates).
2. A slice of `CompiledSecretRequirement` objects (may be empty).

## Postcondition

On successful validation, `try_new()` returns `Ok(WorkflowSourceMetadata)` with:

1. `symbols_count` equal to the length of the input symbols slice.
2. `symbol_bytes` equal to the aggregate UTF-8 byte total of all input symbols.
3. `secret_requirements` preserved as-is from input.
4. No duplicate symbol payloads (enforced during validation).
5. No symbol exceeding the 4,096 UTF-8 byte per-symbol bound.
6. Total symbol count not exceeding 1,000,000.
7. Secret requirement aliases in strictly increasing order.
8. Secret requirement count not exceeding symbol count.

## Invariants

| # | Invariant | Enforcement |
|---|-----------|-------------|
| I-001 | Equal source text maps to exactly one `SymbolId` (no duplicate payloads) | `try_new()` validation |
| I-002 | Symbol payloads are immutable after `try_new()` succeeds | Type system (`Box<[Box<str>]>`) |
| I-003 | `symbols_count` always equals the actual payload count | Derived at construction |
| I-004 | `symbol_bytes` always equals the aggregate UTF-8 byte total | Derived at construction |
| I-005 | Secret requirement aliases are strictly increasing | `try_new()` validation |
| I-006 | Per-symbol UTF-8 bytes ≤ 4,096 | `try_new()` validation |
| I-007 | Symbol count ≤ 1,000,000 | `try_new()` validation |
| I-008 | Secret requirement count ≤ symbol count | `try_new()` validation |
| I-009 | No secret values, environment variable reads, or raw secret bytes retained | Domain design |
| I-010 | Deterministic ordering across independent compilations | Type system |

## Error Taxonomy

| Error | When | Carries |
|-------|------|---------|
| `SymbolTooLong` | Any symbol exceeds 4,096 UTF-8 bytes | `actual: u64`, `limit: u64` |
| `TooManySymbols` | Symbol count exceeds 1,000,000 | None |
| `SymbolIndexOverflow` | Internal: symbol ID index overflows | None |
| `SymbolBytesOverflow` | Internal: aggregate byte count overflows u64 | None |
| `DuplicateSymbol` | Two distinct IDs map to identical payload | `first: SymbolId`, `duplicate: SymbolId` |
| `RequirementsNotStrictlyOrdered` | Secret requirement aliases not increasing | None |
| `TooManyRequirements` | Secret requirements exceed symbol count | None |
| `RequirementNameOutOfBounds` | Secret requirement name references non-existent symbol | `index: usize`, `role: SecretNameRole` |
| `SymbolCountMismatch` | Declared count doesn't match payload count | None |
| `ValidationAllocationFailed` | Allocation fails during validation | None |

## Bound Source

| Bound | Value | Source |
|-------|-------|--------|
| `MAX_SYMBOL_BYTES_PER_VALUE` | 4,096 | velvet-ballistics-MASTER.md § 13 |
| `MAX_VALUES_PER_RUN` | 1,000,000 | velvet-ballistics-MASTER.md § 13 |

## Acceptance Criteria

| # | Criterion | Test |
|---|-----------|------|
| AC-001 | Type definitions exist with correct structure | Unit tests |
| AC-002 | All 10 error variants implemented | Unit tests |
| AC-003 | Empty metadata accepted (0 symbols, 0 requirements) | `empty_metadata_has_no_identifiers` |
| AC-004 | Deterministic symbol ordering | `identifier_order_and_exact_bytes_are_preserved` |
| AC-005 | Exact UTF-8 byte counting | `identifier_order_and_exact_bytes_are_preserved` |
| AC-006 | Declared count mismatch detected | `declared_count_must_match_payload` |
| AC-007 | Duplicate payloads detected | `duplicate_payloads_report_first_and_duplicate` |
| AC-008 | Per-symbol byte limit enforced | `symbol_limit_counts_utf8_bytes` |
| AC-009 | No aggregate 1 MiB ceiling | `no_one_mib_aggregate_ceiling` |
| AC-010 | Symbol count limit enforced | `symbol_count_boundary` |
| AC-011 | Count checked before identity | `oversize_rejects_before_duplicate_check` |
| AC-012 | Secret alias and requirement retained | `source_alias_and_requirement_target_retained` |
| AC-013 | Secret requirements may be empty | `compiled_empty_requirements` |
| AC-014 | Secret requirement name out-of-bounds detected | `requirement_name_out_of_bounds` |
| AC-015 | Requirements not strictly ordered detected | `requirements_not_strictly_ordered` |
| AC-016 | Too many requirements detected | `too_many_requirements` |
