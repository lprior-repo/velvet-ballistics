# Velvet

Velvet is a durable workflow engine with a language of its own. The language is Flowlang, or Flow for short. [The Flowlang Specification](docs/velvet-language.md) defines it. Programs are `.vl` files.

Nothing runs Flow yet. This is what the code does today. [Flowlang status](docs/flowlang-status.md) has the details.

| Format | Today | Standing |
| --- | --- | --- |
| Flow, edition 2.0 | Specified only | The language for new workflows |
| Flow, edition 1.5 | Grammar and graph checks only | [Legacy](docs/velvet-1/legacy-forms.md) |
| Dense Flow | Proved offline against a host contract | Legacy spelling |
| Plan | Proved offline against a host contract | Frozen |
| Compact programs | Checked and run by the `velvet` command | Test profiles |
| YAML | Run by the runtime below | Frozen, to be retired once Flow runs |

Check an edition 1.5 file.

```bash
cargo run --locked -q -p velvet-compiler -- structural docs/velvet-1/valid/label.vl
```

Prove a legacy dense file or a plan against its host contract.

```bash
d=docs/velvet-1/general
cargo run --locked -q -p velvet-compiler -- explain "$d/examples/impact.vl" "$d/contracts/impact.json"
bash scripts/check-velvet-native.sh
```

Run the compact programs.

```bash
cargo build --locked -p vb_compile --bin velvet
target/debug/velvet check crates/vb_compile/examples/dense/gate.vl
target/debug/velvet run crates/vb_compile/examples/dense/gate.vl 11
d=crates/vb_compile/examples/dense
target/debug/velvet run "$d/count.vl" "$d/decisions.rows"
```

See also the [conformance kit](docs/velvet-1/README.md), [review record](docs/velvet-1/REVIEW.md) and [proof compiler guide](docs/velvet-1/general/README.md). The `velvet-proof` command replays arithmetic certificates and keeps the earlier family commands.

## Existing YAML runtime

This is what runs workflows today. Its YAML language is frozen. Strict YAML compiles to validated numeric IR. Shards execute bounded steps, dispatch actions and suspend for external inputs. Fjall stores the journal; Unix sockets carry control commands.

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
- `diff` returns 0 for equivalent workflows (`1s` vs `1000ms`), 1 for semantic changes including executable strings or required capabilities, and 2 on error. It does not compare triggers, so a changed `when` still returns 0. Use `--db <path>` for a stored baseline.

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

- [The Flowlang Specification](docs/velvet-language.md)
- [The Formal Foundation of Flowlang](docs/flowlang-formal.md), with the proofs on paper
- [Flowlang status](docs/flowlang-status.md)
- [Legacy forms](docs/velvet-1/legacy-forms.md)
- [Runtime architecture and YAML contract](velvet-ballistics-MASTER.md)

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
