# VB-202: release visibility recheck

Already repaired by `a152a250f`. The shard declaration now permits Kani as well as tests (`b844eca72`). No production or API change is needed. The four declarations are identical at `f5f5bdf54` and `e208f1eab`.

| Declaration | Source selected only outside normal production |
| --- | --- |
| `crates/vb_runtime/src/shard/mod.rs:39-40` | `shard/tests.rs` and its `shard/tests/test_fixtures.rs` |
| `crates/vb_storage/src/lib.rs:235-236` | `security_tests.rs` |
| `crates/vb_storage/src/lib.rs:242-243` | `tests.rs` |
| `crates/vb_storage/src/lib.rs:246-247` | `vb_2bok_durability_gate_tests.rs` |

Probe at `f5f5bdf54`: for each crate root, run `rustc --edition=2024 --crate-type=lib --crate-name NAME -Copt-level=3 --emit=dep-info=OUT crates/NAME/src/lib.rs` with `-Ldependency` and `--extern` for manifest dependencies from the supplied `vba-ccbcfa875/deps`. Repeat with `--test` and dev dependencies. Compare exact source paths in the first dependency rule. All five paths were absent without `--test` and present with it.

Mutation: restoring just the four old unconditional `pub mod` declarations in a temporary source snapshot put all five paths in the non-test dependency rules. The storage mutant also failed to resolve test-only imports. This checks module selection, not final binary symbols or a linked release build.

Three additional runtime includes (`action_queue/unit_tests.rs`, `shard/types/tests.rs`, `shard/types/format_snapshot_tests.rs`) are read during expansion but each wraps its module in `#[cfg(test)]` at line 1. Their presence in dep-info alone is not evidence of shipped helpers.
