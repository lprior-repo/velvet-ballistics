# VB-251: workflow plans, recovery and verification

## What `at_once` changes

`for_each.at_once` caps concurrency. It is not a promise to process one item at a time or to run a fixed number of threads. For a `set` body the compiler emits `ForEachStart` when the bound is omitted or `1`. With `2` it emits `ForEachConcurrentStart` with width 2, `ConcurrentLaneEnd` and `ConcurrentGroupJoin`. A body containing `do`, `ask` or `wait` takes the serial path even with `at_once: 2`. See the [body eligibility check](../../crates/vb_compile/src/mod_compile_lowering/iteration_body.rs) and [width check](../../crates/vb_compile/src/mod_compile_lowering/bounded_for_each/width.rs).

To inspect the compiler's assertions about emitted nodes, run from the repository root:

```sh
cargo test --locked -p vb_compile --test parallel_for_each_profile
```

The [five tests](../../crates/vb_compile/tests/parallel_for_each_profile.rs) passed when compiled with `rustc --test` against cached `ccbcfa875` dependencies. A standalone probe also checked for a serial start and no concurrent start with each of `do`, `ask` and `wait` at width 2. These checks inspect plans, not execution timing.

## Recovery and checks

Recovery requires a readable history and compatible workflow. [Server startup](../../crates/velvet_ballistics/src/ipc_serve.rs) records runs it sets aside. Storage schema version 1 does not guarantee recovery across builds. See the [downgrade warning](../../CHANGELOG.md#changed) before restarting with open runs.

The [workflow](../../.github/workflows/ci.yml) specifies push and pull request triggers on `ubuntu-latest`. Configuration is not a run result. The local simulation command is `cargo dst check` ([alias](../../.cargo/config.toml), [dispatcher](../../crates/workspace_tests/src/bin/dst/main.rs)). Neither hosted CI nor a simulation campaign was run for this review.

At `e208f1eab`, the changelog's simulation guide and release checklist links point to absent files. Use the dispatcher above for simulations. There is no current checklist at the cited path. Commit `c9c33afe9` removed the checklist, compiled IR guide, final IR coverage matrix and dependency policy. The two surviving named documents contain no generator instructions.
