# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- [Deterministic simulations](docs/deterministic-simulation.md) for queues, timers, shard admission, retries, journal recovery and interrupted workflows. The release campaign includes process crashes, torn writes and replay of bounded TLA+ model transitions.
- Optional per-shard limits and usage snapshots through `Runtime::set_shard_aggregate_capacity` and `Runtime::shard_status`. Standalone shards support `Shard::set_aggregate_capacity` and `ShardConfig::build_with_aggregate_capacity`. `ShardStatus` now reports reserved usage and configured capacity. Code constructing this public struct directly must supply both new fields.

- Open-source governance and legal documentation (`LICENSE-MIT`, `LICENSE-APACHE`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md`, `RELEASE_CHECKLIST.md`).
- Public example workflows and CLI quickstart guide (`examples/minimal.yaml`, `examples/branching.yaml`, `examples/webhook_approval.yaml`, `examples/README.md`).
- Safe-by-default public release preparation script (`scripts/prepare-public-release.sh`) to audit and strip committed internal tracking, evidence, and scratch artifacts before public release.
- Expanded regression, boundary, and edge-case test coverage across `vb_ipc`, `vb_storage`, `vb_runtime`, `vb_http`, `vb_compile`, `vb_validate`, `velvet-ballistics`, and `workspace_tests`.

### Changed

- Recovery validates the complete open-gate batch before publishing a run. Refused admission preserves the journal cursor and no longer emits a successful submission trace.

- Made `.cargo/config.toml` portable by removing host-specific paths and local `sccache` overrides, and completed workspace crate metadata (`rust-version`, `repository`, `homepage`, `readme`, `keywords`, `categories`) with caret-compatible dependency specifications in `Cargo.toml`.
- Updated verification/spec configurations (`specs/`, `verification/verus/`, `fuzz/`, `scripts/`, `.moon/`) and project documentation (`README.md`, `CONTRIBUTING.md`, `docs/`) for consistency with current workspace invariants and lint policies *(static/configuration updates only; Kani, Verus, TLC, Miri, and `cargo-fuzz` were not executed during the codebase audit)*.

### Security & Hardening

- **IPC & Cold HTTP (`vb_ipc`, `vb_http`):** Hardened binary frame/command codec bounds, client/server connection I/O, reactor and handler validation, and HTTP observation/body deadline handling.
- **Persistence & Durability (`vb_storage`):** Hardened Fjall journal append/commit paths, event/header key decoding, admission receipt/digest verification, and executor scope/registration invariants.
- **Compiler, Runtime & CLI (`vb_core`, `vb_compile`, `vb_validate`, `vb_expr`, `vb_yaml`, `vb_runtime`, `velvet-ballistics`):** Hardened expression lowering, control-flow/schema/taint validation, bounded runtime execution transitions, CLI argument parsing, and file I/O error handling.
- **Workspace Safety Lints:** Enforced strict workspace lint discipline (`forbid(unsafe_code)`, `forbid(unwrap_used/expect_used/panic/panic_in_result_fn/todo/unimplemented/dbg_macro/string_slice)`, `deny(arithmetic_side_effects/as_conversions/indexing_slicing)`) across workspace crates, tests, and fuzz sources.

## [0.1.0] - Unreleased (Backend / IR Interpreter Complete)

Initial `0.1.0` milestone completing the formally bounded backend and IR interpreter runtime on Rust 2024 edition (`MIT OR Apache-2.0`).

### Added

- **Cold YAML Compilation & Numeric IR (`vb_yaml`, `vb_expr`, `vb_validate`, `vb_compile`, `vb_core`):**
  - Strict YAML public authoring surface with AST and source maps (`vb_yaml`).
  - Expression lexer, parser, bytecode compiler, and typechecker with bounded expression stacks (64 entries) (`vb_expr`).
  - Control-flow, reference, schema, and data-flow taint/provenance validation (`vb_validate`).
  - Checked numeric lowering producing validated `CompiledWorkflow` numeric IR artifacts with zero YAML, JSON, HTTP, or async runtime on the hot path (`vb_compile`, `vb_core`).
  - Bounded cold HTTP observations (`vb_http`).
- **Bounded IR Interpreter & Runtime (`vb_runtime`, `vb_core`):**
  - Shard-owned in-memory synchronous runtime executing accepted `CompiledWorkflow` IR through a bounded interpreter with frame pools, slot budgets, and defined step-state/error transitions.
  - Native `ActionId` dispatch with runtime data-flow taint and provenance enforcement.
  - Lock-free SPSC trace ring (`rtrb`, 4096 events).
- **Persistence & Recovery (`vb_storage`):**
  - Fjall-backed append-only binary persistence across 9 keyspaces with `blake3` and `crc32c` integrity envelopes, snapshots, and crash recovery.
- **IPC & CLI (`vb_ipc`, `velvet-ballistics`):**
  - Unix domain socket IPC server/client and binary protocol with bounded queues and up to 256 concurrent clients (`vb_ipc`).
  - Single-binary `velvet-ballistics` CLI including semantic workflow revision comparison (`velvet-ballistics diff new.yaml --against old.yaml` / `--db <path>`).
- **Safety Guarantees & Verification (`workspace_tests`, `fuzz`):**
  - Workspace-wide `#![forbid(unsafe_code)]`, checked arithmetic (`deny(arithmetic_side_effects)`), and zero-tolerance lints forbidding `unwrap`, `expect`, `panic`, `todo`, `unimplemented`, `dbg!`, unchecked slicing, and `as` conversions.
  - Cross-crate integration tests, benchmark harnesses (`workspace_tests`), and parser/decoder/IR fuzz targets (`fuzz`).

[Unreleased]: https://github.com/lprior-repo/velvet-ballistics/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/lprior-repo/velvet-ballistics/releases/tag/v0.1.0
