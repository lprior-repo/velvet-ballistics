# Contributing

Use the [pinned toolchain and Unix setup](README.md#quickstart). Run focused tests during development. Before submitting:

```sh
cargo fmt --all --check
cargo check --workspace
cargo clippy --workspace --lib --bins --examples --all-features -- -D warnings
cargo test --workspace
```

- Follow `[workspace.lints]` in `Cargo.toml`. No unsafe code, panic paths, unchecked arithmetic, indexing, slicing or casts in production. Return structured errors. Do not suppress lints to pass a gate.
- Keep execution synchronous and bounded. Keep YAML, JSON, HTTP and async runtimes out of the hot path.
- Test changed behavior in the owning crate or `crates/workspace_tests`. For state or durability changes, run the [simulation and replay checks](docs/deterministic-simulation.md).
- Update the relevant contract when CLI flags, exit codes, IR or public behavior change. See [release checks](RELEASE_CHECKLIST.md).
- Report bugs with the smallest workflow, command, exit code, expected and actual results, OS and Rust version. Follow [SECURITY.md](SECURITY.md) for private reports.

Contributions are dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
