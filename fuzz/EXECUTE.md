# Local correctness fuzzing

From the workspace root, use the pinned nightly and the locked dependencies.

```sh
bash scripts/check-retry-fuzz.sh
```

`cargo dst verify` runs this lane. Each retry harness runs 4,096 libFuzzer inputs with seed 83, at most eight generated operations after a first schedule, 40 bytes, 1 GiB peak RSS and a 15-second process limit. Coverage instrumentation applies to the harness crate. This checks the shipping attempt helpers, not sanitizer coverage of their dependencies or end-to-end ticket ownership.

On failure, keep the input under `fuzz/artifacts/<target>/`, log, toolchain, seed and revision. Replay with the printed binary and the artifact path as its only argument. Minimize a copy, preserve the original and add a regression for the observed outcome. Re-run the failing input and the bounded lane after repair.

## Wider campaigns

Check `fuzz/Cargo.toml` for target names. `stdin_smoke` programs need `--features fuzz`; they are not libFuzzer targets. For instrumented dependency builds use cargo-fuzz with the supported sanitizer and toolchain. Confirm instrumentation, actual executions and reachable assertions before extending a run. Seed valid histories, empty and boundary inputs, and single-field corruptions. Compare typed errors, full state and ordered effects at each step.

Before expanding the campaign, require all declared fuzz targets to build, run seeded 10-second plain and ASan smokes, and retain logs from the approved one-hour ASan runs. Track coverage-only targets and outstanding work in [the plan](RED_QUEEN_MASTER_PLAN.md). A passing retry lane does not qualify the rest of the suite.
