# velvet-ballistics/fuzz

## `fuzz_targets/` — libFuzzer harnesses (real fuzz coverage)

Each file uses `#![no_main]` and `libfuzzer_sys::fuzz_target!`. These are
the canonical fuzz targets. Run with:

```bash
cargo fuzz run <target> -- -max_len=65536 -runs=100000
```

They mutate input via libFuzzer, maintain a corpus, and report coverage.

`ipc_reactor` lets two clients talk to a real server and runtime over a Unix socket: raw
bytes, frames, frames in two halves and reconnects. The server must keep polling, frame its
answers correctly and still answer a client that connects afterwards.

## `regressions/` and `tests/known_inputs.rs`

`regressions/` holds inputs that once crashed a target. `cargo test -p velvet-ballistics-fuzz
--test known_inputs` runs every harness body on them and on boundary inputs without libFuzzer;
`fuzz-regress` replays them through every built target.

## Layout

```text
fuzz/
├── Cargo.toml
├── fuzz_targets/   # libFuzzer harnesses (real fuzz coverage)
├── regressions/    # inputs that once crashed a target
├── corpus/         # libFuzzer corpus (used only by fuzz_targets/)
└── src/            # shared harness bodies (`fuzz_lib`)
```