# Contributing to velvet-ballistics

Thanks for your interest in contributing to **velvet-ballistics**. This guide covers local setup, code safety standards, and pull request expectations.

## Prerequisites

- **Rust toolchain**: Nightly Rust pinned in `rust-toolchain.toml` (`nightly-2026-04-28`, Rust Edition 2024). With [`rustup`](https://rustup.rs/) installed, `cargo` automatically uses the pinned toolchain and components (`rustfmt`, `clippy`, `rust-src`, `miri`, `llvm-tools-preview`).
- **Platform**: Linux or Unix target (Unix domain socket IPC in `vb_ipc` requires a Unix environment; CI targets `x86_64-unknown-linux-gnu`).
- **Optional tooling**: [`moon`](https://moonrepo.dev/) for running the full local verification pipeline (Clippy, panic-surface checks, Miri, Kani, and fuzz smoke tests).

## Building and Testing

Standard Cargo commands work out of the box with no extra tools required:

```bash
# Type-check all workspace crates
cargo check --workspace

# Run the test suite
cargo test --workspace

# Build the CLI release binary
cargo build --release -p velvet-ballistics

# Check formatting
cargo fmt --all --check

# Run Clippy with workspace safety lints treated as errors
cargo clippy --workspace --lib --bins --examples --all-features -- -D warnings
```

If you have `moon` installed, you can also run the repository's task targets:

```bash
moon run :fmt
moon run :check
moon run :test
moon run :lint-src
moon ci
```

## Code Safety Standards

velvet-ballistics enforces strict runtime-safety invariants in `[workspace.lints]` (`Cargo.toml`) and CI:

- **No `unsafe` code**: `#![forbid(unsafe_code)]` is enforced across all workspace crates.
- **Zero panics in production paths**: `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `dbg!`, and `panic_in_result_fn` are forbidden by Clippy lints. Return structured errors instead.
- **Checked arithmetic**: `clippy::arithmetic_side_effects` is denied. Use checked or saturating arithmetic (`checked_add`, `checked_sub`, `checked_mul`, etc.) for all calculations.
- **No unchecked indexing, slicing, or `as` casts**: `indexing_slicing`, `string_slice`, `get_unwrap`, and `as_conversions` are denied/forbidden. Use `.get(...)`, `TryFrom`/`TryInto`, and explicit bounds checks.
- **Bounded resources**: Preserve hard limits on expression stacks, IPC frames, trace rings, and storage/runtime structures. Keep the hot path free of YAML parsing, JSON, HTTP, and async runtime dependencies.
- **No silent lint escapes**: Do not bypass workspace safety lints with `#[allow(...)]` in production code unless explicitly justified and reviewed.

## Pull Request Expectations

- **Keep PRs focused**: Prefer small, self-contained changes with a clear description of what changed and why.
- **Pass checks locally**: Ensure `cargo fmt --all --check`, `cargo clippy --workspace --lib --bins --examples --all-features -- -D warnings`, and `cargo test --workspace` pass before opening a PR.
- **Add tests for behavior changes**: Include unit or integration tests (in the relevant crate or `crates/workspace_tests`) for bug fixes and new functionality.
- **Keep docs in sync**: Update `README.md`, `docs/`, or `CHANGELOG.md` when changing CLI flags, exit codes, IR semantics, or public behavior.
- **License compatibility**: Contributions are dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

## Reporting Issues

- **Bugs**: Open an issue with a minimal reproducing workflow YAML (if applicable), the exact command and exit code, expected vs. actual behavior, and your OS/Rust toolchain details.
- **Feature requests & design proposals**: Describe the use case, boundedness/security implications, and how it fits the compiled-IR architecture in [velvet-ballistics-MASTER.md](velvet-ballistics-MASTER.md).
- **Security vulnerabilities**: Do **not** open a public issue. Follow the reporting instructions in [SECURITY.md](SECURITY.md).
