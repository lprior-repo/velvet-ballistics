# Velvet

Velvet compiles agent workflows. The Velvet 1.5 compiler and proof generator run offline in safe Rust. The older compact command below runs a smaller set of workflows.

```bash
d=docs/velvet-1/general
cargo run --locked -q -p velvet-compiler -- explain "$d/examples/impact.vl" "$d/contracts/impact.json"
bash scripts/check-velvet-native.sh
```

```bash
cargo build --locked -p vb_compile --bin velvet
target/debug/velvet check crates/vb_compile/examples/dense/gate.vl
target/debug/velvet run crates/vb_compile/examples/dense/gate.vl 11
d=crates/vb_compile/examples/dense
target/debug/velvet run "$d/count.vl" "$d/decisions.rows"
```

See the [Velvet 1.5 specification](docs/velvet-language.md), [conformance kit](docs/velvet-1/README.md) and [review record](docs/velvet-1/REVIEW.md). The [general dense compiler](docs/velvet-1/general/README.md) checks all twelve Flow operations and the six-model plan profile offline. See the [combined plan](docs/velvet-1/general/examples/impact.vl). The velvet-proof command replays arithmetic certificates and retains the earlier family commands. The velvet command executes the three compact profiles. The [run-flow command](docs/flow-runtime.md) executes checked Flow files with `pass`, `choice` and `succeed` nodes on the workflow runtime.

## Existing YAML runtime

A synchronous workflow runtime. Strict YAML compiles to validated numeric IR. Shards execute bounded steps, dispatch actions and suspend for external inputs. Fjall stores the journal; Unix sockets carry control commands.

### YAML quickstart

Use Unix and `rustup` with the nightly pinned in `rust-toolchain.toml` (Rust 2024, Linux x86-64 CI). From the repository root:

```bash
cargo build --release -p velvet-ballistics
vb=./target/release/velvet-ballistics
"$vb" help
"$vb" validate examples/minimal.yaml
"$vb" verify examples/minimal.yaml
"$vb" diff examples/minimal.yaml --against examples/minimal.yaml
"$vb" compile examples/minimal.yaml --emit ir --out /tmp/minimal.vbir
"$vb" graph examples/minimal.yaml
input=$(mktemp)
"$vb" run examples/minimal.yaml --input-bin "$input" --durability none
rm -f "$input"
```

- `--input-bin` takes a file, not stdin. Use an empty file for no required inputs or a Postcard-encoded `SlotValue` slice.
- Use `--db <path>` with `--durability strict` or `journaled` for persistence.
- `diff` returns 0 for equivalent workflows (`1s` vs `1000ms`), 1 for semantic changes including executable strings or required capabilities, and 2 on error. Use `--db <path>` for a stored baseline.

## Workflow inputs and collection limits

Input slots follow YAML declaration order. Supply positional values in that order. Swapping two declarations changes the workflow’s semantic identity even when both inputs have the same type.

For `for_each`, `at_once` is an upper bound, not a promise of simultaneous execution. A value above one can select a concurrent plan and increase its frame budget. The current deterministic driver still processes one item at a time in input order. Bodies containing `do`, `ask` or `wait` use the serial plan.

For `collect`, `pages` limits the number of pages and `items` limits the number of entries per page. Specify at least one positive bound. The omitted bound defaults to **one**. With `pages: 3` alone, a five-entry list fails with `CollectItemLimitExceeded` before the body runs. Add `items: 2` to process it in three batches of 2, 2 and 1.

## Workspace

| Change | Crates under `crates/` |
| --- | --- |
| YAML, validation, expressions, lowering | `vb_yaml`, `vb_validate`, `vb_expr`, `vb_compile` |
| IR, frame, values, engine | `vb_core` |
| Shards, actions, timers | `vb_runtime` |
| Journal, snapshots, recovery | `vb_storage` |
| Binary Unix IPC, cold HTTP observations | `vb_ipc`, `vb_http` |
| CLI, cross-crate tests and benchmarks | `velvet_ballistics`, `workspace_tests` |

## Documentation

- [Architecture contract](velvet-ballistics-MASTER.md)

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
