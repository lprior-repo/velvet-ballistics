# Migration Manifest: WorkflowParts Integration of Source Metadata

**Bead:** vb-8eocj.4.1 "Define immutable source symbol and named-secret metadata boundary"
**Contract:** contracts/vb-8eocj.4.1/contract.md
**Status:** Draft (for future WorkflowParts integration beads)
**Last reviewed:** 2026-12-03

## Purpose

This manifest identifies every WorkflowParts constructor, decode, and persistence
path that must be updated to carry `WorkflowSourceMetadata`. This bead defines
the domain boundary only; integration into WorkflowParts is a separate bead.

## Constructor Paths

| Crate | Location | Change Required |
|-------|----------|-----------------|
| `vb_compile` | `crates/vb_compile/src/mod_compile_lowering/compile_source_finish.rs:36` | Already calls `WorkflowSourceMetadata::try_new`; add `source_metadata` field to `WorkflowParts` |
| `vb_runtime` | Runtime `WorkflowParts` construction | Add optional `source_metadata: Option<WorkflowSourceMetadata>` field |
| `fuzz` | `crates/vb_runtime/fuzz_targets/workflow_target.rs:62` | Set `source_metadata: None` for fuzz targets |

## Decode Paths

| Crate | Location | Change Required |
|-------|----------|-----------------|
| `vb_core` | Workflow decoding | Add `source_metadata` field parsing from `MetadataWire` |

## Persistence Paths

| Crate | Location | Change Required |
|-------|----------|-----------------|
| `vb_core` | Workflow serialization | Add `source_metadata` field to serialized form |
| `vb_journald` | `crates/vb_journald/src/operations/persist_workflow.rs:38` | Persist `source_metadata` with workflow |
| `vb_journald` | `crates/vb_journald/src/operations/delete_workflow.rs:34` | Delete `source_metadata` on workflow deletion |

## Runtime Access Paths

| Crate | Location | Change Required |
|-------|----------|-----------------|
| `vb_runtime` | `crates/vb_runtime/src/handlers/runs.rs:179` | Add `source_metadata()` accessor, check in `run_input` handler |
| `vb_runtime` | Runtime prefix seeding | Call `prefix.rs:seed_source_symbols()` when restoring workflow |

## Test Fixtures

All test fixtures that set `source_metadata: None` must continue to compile after
integration:

- `crates/vb_runtime/tests/runtime_target.rs:47`
- `crates/vb_runtime/src/handlers/runs_tests.rs:70`
- `fuzz/src/workflow_target.rs:62`
- `crates/vb_reference/src/flow_target.rs:46`

## Verification Commands

After WorkflowParts integration:

```bash
# Run full test suite including source_metadata
cargo test -p vb_core --lib -- source_metadata
cargo test -p vb_compile --lib -- source_symbols
cargo test -p vb_runtime --lib -- source_metadata

# Verify runtime access
cargo test -p vb_runtime --lib -- runs::tests
```
