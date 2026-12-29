# VB-193: hotpath and doc taint gates

On ccbcfa875 plus the VB-193 scanner changes, run `hotpath-scan` at the
repository root and `check-doc-taint-consistency velvet-ballistics-MASTER.md`.
The latter passes. The former exits 2: 2,058 classified paths, 27 justified
matches, 143 violations in 45 files, zero unused allowances. These are line/token
matches, not 143 distinct allocations. 25 are imports. Counts by token:
65 IndexMap, 57 HashMap, 13 BTreeMap, 6 IndexSet and two channel-related hits.

| Source | Hits | Why they match |
|---|---:|---|
| vb_core budget + workflow | 21 | Budget counter and concurrent composition caches (19), lane-slot writer table (2) |
| vb_core replay + value_store | 9 | Replay collect state in step/types (2), field and taint indices in checkpoint, insert and list_ops (7) |
| vb_runtime shard/types | 45 | Command queue, quota and migration indices (17), run aggregate and terminal maps/sets (17), shard tables (11) |
| vb_runtime shard outside types | 17 | Fencing (5), timers (1), pending and run slots (3), gate restore (2), value reservations (3), model-only BTreeMaps (3) |
| vb_runtime outside shard | 26 | Action lookup (3), queue (2), frame shapes (2), manual gate replay (8), set-aside queries (2), recovery rows (5), checkpoint progress and retry tickets (4) |
| vb_storage | 25 | Journal artifact index (2), staged writer inputs (3), scalar replay (2), replay summary submodules (12), recovery replay evidence tables (6) |

The queue's single `std::sync::mpsc::sync_channel` call matches both the
namespace and the `channel(` substring. This is a bounded channel, not evidence
of two unbounded channels. `shard/scheduler_model.rs` and `shard/action_calls_model.rs`
are included from `runtime.rs` under `cfg(test)` and `runtime_tests.rs` respectively.
The path classifier cannot infer those module edges. Neither substring matching
nor coverage was relaxed. Runtime allocation properties need separate review.

Removed five obsolete path/token pairs, without moving approvals. The old
`replay/step.rs`, `action_queue.rs` and storage `recovery/replay/summary.rs`
rows no longer cover the split modules above. Neither shard chunk 001 nor 004
contains IndexSet now. The aggregate and gate restore uses remain visible.

Missing or redirected mandatory roots now fail before any output. Both a
redirect to an empty directory and a noncanonical allowance path failed the new
CLI regressions before the fixes (exit 0 instead of 1 and 2 instead of 3).
The stale-only control and a mutated real master document also fail their gates.
Verification: standalone rustc, 24 hotpath and 82 doc CLI tests passed. No Cargo,
Moon or whole-workspace run. CI dependency wiring belongs to the coordinator.
