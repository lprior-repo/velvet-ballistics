# Test Plan: Immutable Source Symbol and Named-Secret Metadata Boundary

**Bead:** vb-8eocj.4.1 "Define immutable source symbol and named-secret metadata boundary"
**Contract:** contracts/vb-8eocj.4.1/contract.md
**Status:** Accepted
**Last reviewed:** 2026-12-03

## Test Strategy

Tests verify the `WorkflowSourceMetadata` domain types, validation, error taxonomy,
secret requirement metadata, and all invariants. Tests live in:

- `crates/vb_core/src/workflow/source_metadata/tests.rs` (unit and integration)

## Unit Tests

### Empty Metadata

- `empty_metadata_has_no_identifiers`: Empty metadata accepted with 0 symbols, 0 requirements.

### Identifier Ordering and Byte Counting

- `identifier_order_and_exact_bytes_are_preserved`: 6 symbols in specific order, exact
  UTF-8 byte counting (including Unicode), symbols count matches length.

### Declared Count Mismatch

- `declared_count_must_match_payload`: Declared count different from payload count
  rejected with `SymbolCountMismatch`.

### Duplicate Symbol Detection

- `duplicate_payloads_report_first_and_duplicate`: Identical payload assigned to two
  distinct identifiers rejected with `DuplicateSymbol` carrying both IDs.

### Per-Symbol Byte Limit

- `symbol_limit_counts_utf8_bytes`: 2048×"é" (4096 bytes) accepted; 4097 bytes rejected
  with `SymbolTooLong`.

### No Aggregate Ceiling

- `no_one_mib_aggregate_ceiling`: 257 symbols × 4096 bytes = 1,052,672 bytes accepted
  (no aggregate 1 MiB ceiling).

### Symbol Count Boundary

- `symbol_count_boundary`: 1,000,000 symbols accepted (boundary).
- `oversize_rejects_before_duplicate_check`: 1,000,001 symbols rejected with
  `TooManySymbols` before identity check.

### Secret Requirement Retention

- `source_alias_and_requirement_target_retained`: Both alias and requirement symbol IDs
  retained in `CompiledSecretRequirement`.

### Empty Secret Requirements

- `compiled_empty_requirements`: Empty requirements slice accepted.

### Secret Requirement Name Out-of-Bounds

- `requirement_name_out_of_bounds`: Requirement name referencing non-existent symbol
  rejected with `RequirementNameOutOfBounds`.

### Requirements Not Strictly Ordered

- `requirements_not_strictly_ordered`: Decreasing or equal alias IDs rejected with
  `RequirementsNotStrictlyOrdered`.

### Too Many Requirements

- `too_many_requirements`: More requirements than symbols rejected with
  `TooManyRequirements`.

## Given/When/Then Scenarios

### Scenario 1: Empty Metadata

- **Given** a workflow with no source text
- **When** the compiler constructs source metadata with no symbols
- **Then** empty `WorkflowSourceMetadata` accepted with 0 symbols, 0 bytes

### Scenario 2: Single ASCII Symbol

- **Given** a workflow with one ASCII identifier
- **When** the compiler constructs source metadata
- **Then** `WorkflowSourceMetadata` accepted with 1 symbol, 1 byte

### Scenario 3: Unicode Identifiers

- **Given** identifiers with multi-byte UTF-8 characters
- **When** the compiler constructs source metadata
- **Then** each identifier gets unique `SymbolId`, byte count reflects UTF-8 size

### Scenario 4: Duplicate Payload Detection

- **Given** two identifiers with identical UTF-8 payload
- **When** the compiler attempts to construct source metadata
- **Then** `SourceMetadataError::DuplicateSymbol` identifying both identifiers

### Scenario 5: Per-Symbol Byte Limit

- **Given** an identifier with payload > 4,096 UTF-8 bytes
- **When** the compiler attempts to construct source metadata
- **Then** `SourceMetadataError::SymbolTooLong` returned

### Scenario 6: Symbol Count Boundary

- **Given** a workflow with exactly 1,000,000 identifiers
- **When** the compiler constructs source metadata
- **Then** `WorkflowSourceMetadata` accepted

### Scenario 7: Named Secret Declaration

- **Given** a workflow declaring a named secret `token: TOKEN`
- **When** the compiler constructs source metadata
- **Then** `CompiledSecretRequirement` with alias for `token`, requirement for `TOKEN`

### Scenario 8: Empty Secret Requirements

- **Given** a workflow with symbols but no secret declarations
- **When** the compiler constructs source metadata
- **Then** `WorkflowSourceMetadata` with empty `secret_requirements` accepted

### Scenario 9: Secret Requirement Out-of-Bounds

- **Given** a secret requirement referencing a non-existent symbol ID
- **When** the compiler constructs source metadata
- **Then** `SourceMetadataError::RequirementNameOutOfBounds` returned

### Scenario 10: Requirements Not Strictly Ordered

- **Given** secret requirements with decreasing or equal alias IDs
- **When** the compiler constructs source metadata
- **Then** `SourceMetadataError::RequirementsNotStrictlyOrdered` returned

### Scenario 11: No Secret Value Resolution

- **Given** source metadata with a named secret requirement
- **When** inspecting the metadata
- **Then** no secret values, environment variable reads, or raw secret bytes present

## Property Tests

Property-based tests for the `WorkflowSourceMetadata` invariants use proptest
in `crates/vb_core/tests/vb_qi37_2_5_boundedness_adversarial.rs`:

- Any sequence of ≤ 1,000,000 strings with per-symbol UTF-8 bytes ≤ 4,096 constructs
  valid `WorkflowSourceMetadata`.
- Strings exceeding 4,096 bytes always fail with `SymbolTooLong`.
- Sequences exceeding 1,000,000 elements always fail with `TooManySymbols`.
- Duplicate payloads always fail with `DuplicateSymbol`.
- Metadata construction never panics.

## Mutation Testing

Mutation resistance tests in `crates/workspace_tests/tests/vb_f1_source_arena_contract.rs`:

- Bound relaxation: per-symbol 4,096 → 4,097, count 1,000,000 → 1,000,001
- Duplicate detection disable
- Byte counting corruption
- Secret requirement validation disable
- Ordering validation disable
- Slot validation disable

## Verification Commands

```bash
# Run source_metadata unit tests
cargo test -p vb_core --test source_metadata --no-fail-fast

# Run property-based tests
cargo test -p vb_core --test vb_qi37_2_5_boundedness_adversarial --no-fail-fast

# Run mutation resistance tests
cargo test -p workspace_tests --test vb_f1_source_arena_contract --no-fail-fast
```
