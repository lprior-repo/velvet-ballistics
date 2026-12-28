# Group 13: startup service

Of 30 rows, two new actions cover IPC serving after startup, two helpers are
excluded, and the 26 `measure (Claude)` rows stay with their owner. No production
changes or disagreements. The post-startup models are separate from
StartupIsolation so a serving turn does not multiply the recovery graph.

* `IpcJournalService::turn` in the `cmd_ipc_serve` loop flushes before polling,
  then ticks and flushes again on an ordinary poll. ServeTurn replays an idle
  socket, one queued inspection and 65 journal entries in batches of 64 and 1.
  A duplicate in either batch must preserve its pending suffix and old record.
  Only an entry refusal leaves the command pending. Compare the exact durable
  prefix, typed result, pending count and command depth. Poll shutdown, socket
  errors, tick failures and crash recovery are outside this projection.
* `StorageWorkflowResolver::prepare_runtime` is called by IPC `admit_submission`
  after resolution, not by startup scanning. PrepareRuntime starts with an empty
  registry or a prior installation and prepares a present or absent requirement.
  Two real submissions probe the resulting names, including refusal with
  `SecretUnavailable`. No secret values are read by the replay.
* `resolve_workflow` only reads and decodes. `write_best_effort_holder_pid`
  updates diagnostic metadata after successful flock, not ownership or run state.

`scripts/check-runtime-models.sh` uses `java -XX:+UseParallelGC -Xmx384m -cp
"$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -seed 0 -fp 0 -config "$name.cfg" "$name"`.
ServeTurn: 9 generated, 6 distinct, depth 2, 3 rows. PrepareRuntime: 9 generated,
4 distinct, depth 3, 4 projected rows. Both check TypeOK and safety with deadlock
checking on, no symmetry, constraints, fairness or liveness. Four TLC mutants
failed as intended: skipping the last batch (FlushBoundary), ticking on entry
refusal (TickBetweenFlushes), losing a prior name (KeepAvailable), and publishing
an absent name (OnlyRequestedAndPresent).

At `1b58a4c2b` each exact CLI replay passed under `-Cinstrument-coverage`;
LLVM hits in `ipc_serve.rs` at 164 and 231 mapped through
`scripts/census-coverage-rows.awk` to both new claims. Other ledger rows were
retained, not remeasured. `LC_ALL=C` dst census reproduced the bound manifest.
Both clean archive replays passed. Four single-fault archive runs failed: no
entry flush consumed the inspection on refusal (0 pending instead of 1), no
tick left it pending (1 instead of 0), no final flush returned alive instead of
duplicate, and no install refused the present-name workflow. Total 8/8 rejected.

Final gates at `699b71894`: the initial dispatch check caught missing action
registrations. After registering both `Next` operators and recompiling, the exact
shipping check and all 89 dst tests passed. Full all-feature workspace recheck:
19,611 passed, 0 failed, 4 ignored. Runtime models, production binding (project
Verus 0.2026.12.13), inner drift, Flux guards, formatting and product clippy with
`-D warnings` passed. No repository-wide LLVM remeasurement or liveness claim.
