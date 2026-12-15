# velvet-ballistics

A formally bounded workflow runtime for AI agent orchestration.

**TigerBeetle's engineering discipline applied to LangGraph's market.**

velvet-ballistics is a nightly-Rust, single-binary orchestration engine. Strict YAML is the current public authoring surface: the cold compiler produces validated numeric IR, the runtime executes accepted IR through a bounded interpreter, dispatches native actions, and persists events through Fjall-backed append-only storage. The current milestone is Backend / IR Interpreter Complete. Rust workflow code generation and native UI work are outside that milestone. The hot path contains no YAML interpretation, HTTP, JSON, or async runtime.

## Why This Exists

Existing workflow engines (Temporal, Inngest, Prefect, BullMQ) share a common trait: they trust the runtime to behave. They don't bound memory, don't track information flow, and often keep source-like workflow structure in the runtime. This works for traditional workflows but fails for AI agent orchestration where:

- **Agent loops can explode** — unbounded retry, fan-out, and list processing need hard resource limits, not soft timeouts
- **Secrets leak through control flow** — a secret-tainted value choosing which public branch runs is an information channel
- **Runtime ambiguity compounds** — agent workflows need accepted artifacts, replayable evidence, and explicit resource budgets before execution

The current architecture provides:

| | velvet-ballistics | Temporal | LangGraph |
|---|---|---|---|
| Formal resource bounds | Checked arithmetic, bounded frames, slot budgets | Timeouts only | No |
| Taint tracking | Data-flow taint and provenance markers | No | No |
| IR compilation | `CompiledWorkflow` numeric artifact with exact semantics | Interpreted history/worker model | Interpreted graph model |
| Runtime boundary | IR interpreter only; no runtime YAML/JSON/HTTP | Service/runtime boundary | Python object graph/runtime |
| Public authoring | Strict YAML → accepted numeric IR | Workflow source as runtime object | Graph source as runtime object |

## Architecture

```text
YAML source (cold public authoring surface)
  -> strict parser and canonical source validation
  -> typed expressions, lexical scopes, and checked numeric lowering
  -> validated CompiledWorkflow numeric IR
  -> bounded IR interpreter
  -> shard-owned in-memory runtime (bounded synchronous execution)
  -> native ActionId dispatch with taint enforcement
  -> Fjall binary persistence (12 keyspaces, blake3+crc32c envelopes)
  -> Unix domain socket IPC (bounded queue, 256 concurrent clients)
  -> SPSC trace ring (rtrb, 4096 events)
```

## Workspace

```text
crates/vb_core            Compiled IR, engine, frame, value store, diagnostics
crates/vb_http            Bounded cold HTTP observations
crates/vb_yaml            Cold YAML parser, AST, and source maps
crates/vb_validate        Control-flow, reference, schema, taint validation
crates/vb_expr            Expression lexer, parser, bytecode, typecheck
crates/vb_compile         Strict YAML compilation pipeline and checked IR lowering
crates/vb_storage         Fjall journal, envelope, recovery, snapshots
crates/vb_runtime         Shard engine, action dispatch, primitives, frame pool
crates/vb_ipc             Unix domain socket server/client, binary protocol
crates/velvet_ballistics  Single-binary CLI (`velvet-ballistics`) and command dispatcher
crates/workspace_tests    Cross-crate integration tests and benchmark harnesses
fuzz/                     Parser, decoder, and IR fuzz targets
```

## Safety Guarantees

- **`#![forbid(unsafe_code)]`** across all crates
- Checked arithmetic everywhere (`deny(arithmetic_side_effects)`)
- No `unwrap`, `expect`, `panic`, `todo`, or `unimplemented`
- No unchecked indexing, slicing, or `as` conversions
- Bounded expression stacks (64 entries), bounded IPC frames, bounded trace rings
- Every runtime transition has a defined error, a defined step state, and a defined journal event

## Prerequisites

- Use `nightly-2026-04-28` with Rust 2024. In the repository checkout, [`rustup`](https://rustup.rs/) reads `rust-toolchain.toml` to select the pinned toolchain and its components (`rustfmt`, `clippy`, `rust-src`, `miri`, and `llvm-tools-preview`). The project has no verified minimum stable Rust version.
- **Platform**: Linux or Unix target (Unix domain sockets are required for `vb_ipc`; `rust-toolchain.toml` targets `x86_64-unknown-linux-gnu`).
- **Build tools**: Standard `cargo` is sufficient to build, test, and run the binary. [`moon`](https://moonrepo.dev/) is optional for running the full verification and CI pipeline.

## Quickstart

Build the release binary with Cargo:

```bash
cargo build --release -p velvet-ballistics
```

Run the core workflow commands against `examples/minimal.yaml`:

```bash
# Validate workflow syntax, types, references, and taint rules
./target/release/velvet-ballistics validate examples/minimal.yaml

# Run bounded verification (profiles: quick, standard, full)
./target/release/velvet-ballistics verify examples/minimal.yaml

# Compare two workflow revisions for semantic changes (exit 0 = equivalent, 1 = changed, 2 = error)
./target/release/velvet-ballistics diff examples/minimal.yaml --against examples/minimal.yaml

# Compile YAML into a validated binary IR artifact
./target/release/velvet-ballistics compile examples/minimal.yaml --emit ir --out /tmp/minimal.vbir

# Inspect the workflow execution graph
./target/release/velvet-ballistics graph examples/minimal.yaml

# Execute the workflow in-memory (empty input file when no required inputs are declared)
EMPTY_INPUT=$(mktemp)
./target/release/velvet-ballistics run examples/minimal.yaml --input-bin "$EMPTY_INPUT" --durability none
```

Notes:
- Workflow inputs are file-based only (no stdin or `-` path). `--input-bin` accepts an empty file when a workflow has no required inputs, or a `postcard`-encoded `SlotValue` slice otherwise.
- `--durability` accepts `strict`, `journaled`, or `none`. Pass `--db <path>` with `strict` or `journaled` to persist runs to Fjall storage.
- `diff` also accepts `--db <path>` to compare against a stored baseline. Changes to executable strings or required action capabilities count as semantic changes (exit `1`); equivalent source spelling, such as `1s` and `1000ms`, does not (exit `0`).
- Run `./target/release/velvet-ballistics help` to see all subcommands and exit codes.

### Development Commands

```bash
# Type-check and test the workspace with Cargo
cargo check --workspace
cargo test --workspace

# Simulations and boundary checks across all workspace packages
cargo dst
cargo dst --help

# Optional: full moon pipeline if moon is installed
moon run :check
moon run :test
moon run :lint-src
moon ci
```

## Documentation

- [Deterministic simulation tests](docs/deterministic-simulation.md) — run, shard and replay the runtime and storage checks
- [velvet-ballistics-MASTER.md](velvet-ballistics-MASTER.md) — authoritative architecture contract, phase tracker, and implementation acceptance criteria (77+ normative sections covering runtime semantics, expression grammar, taint lattice, journal schemas, IPC transport, security threat model, and more)
- [docs/compiled-ir.md](docs/compiled-ir.md) — YAML lowering, input admission, artifact compatibility, and supported recovery boundaries
- [CHANGELOG.md](CHANGELOG.md) — release history and notable changes
- [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md) — steps for future releases
- [CONTRIBUTING.md](CONTRIBUTING.md) — development setup, safety standards, and pull request guidelines
- [SECURITY.md](SECURITY.md) — security policy and vulnerability reporting

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
