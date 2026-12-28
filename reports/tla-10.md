# Group 10: scheduling, cancellation and shutdown

Of 49 listed rows, 35 have individual measured bindings and four are read-only. The ten `measure (Claude)` rows were not reassigned. `shard_for_mut`, `shard_for_run_mut` and `migration_shard_pair` select borrows. `preflight_observed_slots` validates buffer shape and emptiness. `tick_shard` is retained as a public directive API exercised by the ownership and scheduler replays.

## Bounded evidence

`scripts/check-runtime-models.sh --update-fixture` then check mode, single-worker TLC with seed and fingerprint index 0, adjacent configs:

| Model | Generated / distinct | Fixture rows | Production comparison |
|---|---:|---:|---|
| RunSlots | 3391 / 226 | 225 | Two competing keys, one slot per table, one terminal sentinel. Checkout, check-in, publication and removal compare prior values, exact refusals and both tables. No journal writes. |
| ShardOwnership | 688 / 261 | 553 | Two shards, three IDs, capacity two. Restore after source staging or after target fencing and ownership refusal. Check FIFO, pending indices, fences and quota. |
| ShardScheduler | 3710 / 1585 | 6983 | Compose normal ticks in shard order for plain and observed rounds. Compare directed shutdown to quiescence, including commands left behind. |
| EmptyTerminal | 12 / 8 | 4 | No evidence or retry admission. Append finish/failure after submission, then retire. A full journal restores the run without advancing counters. |

LLVM instrumentation of eight exact tests at `c9cb129c5` confirmed all 35 assigned claims. The proposed TerminalCommit replay reached neither empty-evidence helper, so EmptyTerminal calls both directly. ResumeBoundary, TerminalCommands, DriveCommit and TickTurns cover the other lifecycle rows. The census was regenerated and checked under `LC_ALL=C`. This is a finite replay comparison, not a proof of all Rust executions.

## Negative controls and gates

TLC rejected replacing the checkout owner at capacity, clearing a different checkout, publishing after refusal, removing another key, reversing the source FIFO on abort and retiring on journal refusal.

All 35 measured functions were mutated separately in a scratch copy. Each exact replay failed, then all eight passed after restoration. Mutations by replay:

- Scheduler (6): lie about liveness, skip observed slots, OR the votes, return alive after shutdown, force a stopped observation, omit draining.
- Ownership (13): skip transfer or dispatch, change Continue's outcome, swallow refusal, leave fences set, skip staging/restoration, lose target prefix or source tail.
- Slots (6): invert checkout success, omit either removal, ignore either capacity, force Running on every publication.
- Empty terminal (2): swap success and failure cleanup independently.
- TickTurns, DriveCommit, ResumeBoundary and TerminalCommands (8): skip a ready drive, refuse or omit retention, change resume status, skip resumed drive, misapply rollback, erase the terminal marker, substitute cancel for kill.

## Final gates

The first workspace run exposed missing DST action registrations. After registering both models, all 89 DST tests and a fresh locked all-feature workspace run passed (19,611 passed, 0 failed, 4 existing ignores). Formatting, product clippy with warnings denied, runtime models, pinned Verus production binding, production-inner drift and Flux guards passed. No production behavior changed or disagreed with the replay. No required gate omitted. The separate ignored crash matrix and out-of-group measurements were not run.
