# Plan: test dry run (vb-5jxav)

## Context
Bead vb-5jxav ("test dry run") adds a simple sanity test to validate the test infrastructure works. This establishes a baseline test that confirms vb_core types, workflows, and validation can be exercised in the test harness.

## Contract
- **Preconditions:** `crates/vb_core` builds successfully; test harness supports `crates/vb_compile/tests/`
- **Postconditions:** New test `dry_run_sanity` runs and passes; validates vb_core type construction and workflow validation
- **Invariants:** Tests use only public API; no `unsafe`, `unwrap`, `expect`, `panic`, `todo`, `dbg`; tests compile under Holzman Rust zero-panic rules
- **Error cases:** Test fails if workflow validation rejects a valid nop workflow; test fails if type construction returns wrong values

## EARS Requirements
1. **Happy path:** When the test suite runs, the dry run sanity test shall construct and validate a nop node and workflow, passing successfully.
2. **Error path:** If a valid nop workflow fails validation, the test shall fail with the validation error message.
3. **Unwanted behaviour:** The dry run test shall NOT require network access, external processes, or environment-specific configuration; it shall run purely in-process.

## Files to Change
- `crates/vb_compile/tests/dry_run_sanity.rs` (new): Sanity test validating vb_core type construction and workflow validation

## Test Plan
### Unit tests (already in dry_run_sanity.rs)
- `dry_run_nop_node_constructs`: Validates a nop CompiledNode can be constructed with correct field values
- `dry_run_nop_workflow_compiles`: Validates a compiled workflow with one nop node passes validation
- `dry_run_action_id_newtype`: Validates ActionId newtype construction and conversion

### Command to verify
```bash
moon ci
```
or, if moon fails due to environment:
```bash
cargo test -p vb_compile --test dry_run_sanity
cargo check
cargo clippy
```

## Acceptance Criteria
1. `dry_run_sanity.rs` exists and compiles without warnings under `--cap-lints warn`
2. All three tests in `dry_run_sanity.rs` pass
3. `cargo clippy --tests` on `crates/vb_compile` passes with zero warnings
4. `cargo fmt --check` passes on the new file
5. `moon ci` passes (or equivalent gate if moon is unavailable)

## Phased Tasks
### Phase 1: Write dry run sanity test (this plan)
- Create `crates/vb_compile/tests/dry_run_sanity.rs` with three tests
- Verify tests compile and pass
- Verify linting and formatting

## Risks
- sccache may fail in this environment; if so, run without `SCCACHE` environment variables
- If moon is not available, fall back to manual `cargo test` / `cargo clippy` / `cargo fmt` gates

## Assumptions
- The existing test infrastructure in `crates/vb_compile/tests/` supports new tests without registration
- `vb_core` public API is stable for constructing nop nodes and workflows
- Holzman Rust rules forbid `unsafe`, `unwrap`, `expect`, `panic`, `todo`, `dbg` in tests
