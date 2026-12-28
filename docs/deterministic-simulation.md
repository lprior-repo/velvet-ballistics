# Deterministic simulation tests

Keep the revision, logs, seeds and failure artifacts. Leave the checkout unchanged between revision checks.

```sh
cargo dst check
VB_DST_SEED=73 VB_DST_CASES=1 VB_DST_WORKFLOW_CASES=1 cargo dst check
cargo dst verify
```

`check` runs named Rust tests (128 runtime seeds by default). `release` runs 4,096 runtime and 64 workflow seeds plus fixed checks. `verify` adds models, verifiers and mutation controls. Release evidence requires a clean, unchanged revision. A dirty override is for local diagnosis only. Replay with the same code and entire queue capacity loop: draws share a stream.

Use Java with `TLA2TOOLS_JAR` pointing to TLA+ tools 1.8.0, Kani, Flux with Z3 and fixpoint, Elan, and Verus with matching Rust, verusfmt, ripgrep and Perl. Linux WAL checks need `strace`. The Verus scripts prefer `target/verus-tools/verus-x86-linux/verus` over `PATH` (tested: `0.2026.12.13.c2ee748`, Rust `1.100.1`). The first Lean build needs network access: `bash scripts/veil-lake.sh --try-cache build @veil/+Veil`.

When adding a required test, update `required.txt`, review the name changes and pin the reported BLAKE3 digest in `runner/audit.rs`. The digest covers sorted, unique names, each followed by LF. Never refresh it to bypass a missing test.

## Which states run against the implementation?

These are separate bounded domains, not a whole-program proof. Check each model's configuration for fairness and bounds. TLC checks progress; replay checks observable transitions. `cargo dst check` consumes fixtures; `verify` also checks their generation. See [proof gaps](proof-gaps.md) for the historical audit.

| Domain | Bounds and comparison |
| --- | --- |
| ControlInventory | 64 ordinary frame pairs and 64 missing addresses against complete checkpoints; 24 workflow and 24 journal lifecycle pairs; 40 corrupt-history refusals; 168 shard operations. Check 31 routes and nine branch outcomes. |
| HandlerClosure | `cargo dst handler-graph` lists direct Shard calls and body digests. Review changes before updating `shard_handlers.tsv`. TLC expands each command under weak fairness and checks which commands can reach sensitive writes. This is static reachability, not execution; aliases, free functions and trait calls are outside the graph. |
| HandlerRearm / RetryGrant | Six rearm cases check all six step states, PC, slot and taint. One failed action, 512 retry identity masks, a fresh fence, stale and wrong-ABI completions and duplicates. |
| JournalProjection | For 37 variants, check strict batch and reopen (the generic writer rejects continuation carriers), lifecycle, terminal status, attempt and replay with a preceding higher step and resolved action. These are dispatch probes, not legal workflow histories. |
| IpcHeader / IpcDispatch | 171 header cases; 33 inputs, a cancel for an unknown run among them, through both direct delivery and a Unix socket. Compare replies, shutdown, queue and active counts before dispatch, after dispatch and after one tick. One volatile shard; socket replies have eight poll turns. |
| DeliverySettlement | A socket cancel is acknowledged before it runs. One run, two requests, completion and retirement in between, a refused append and a torn one. Only a refusal that wrote nothing is dropped; anything else stops the shard. A torn append cannot be produced through the shard, so that row checks the decision alone. |
| ListenerAccept | Three clients, two faults (no free descriptor, an interrupted call, a broken listener), two calls a turn, edge-triggered readiness. A turn that did not see the line empty comes back by itself; only a broken listener ends the service. The Rust replay covers the decision; the socket loop is exercised by `connection_tests` and `ipc_serve_availability`. |
| ConnectionLifecycle | Three clients for two places, a limit of two ticks. One frame never outlasts the limit, a full table closes nobody unheard, and whoever is displaced had every earlier request read. The Rust replay covers the decisions; `connection_tests` drives the socket loop. |
| StartupIsolation | Three stored runs, five recovery outcomes each, at most one refusal that changed history, two starts. One unrecoverable run never blocks the others; an overdue run is failed once. The Rust replay covers the decision; `ipc_startup_recovery_tests` covers the journal effects. |
| ReactorLifecycle | Ten schedules, 27 steps. `Drain` includes the next read returning `WouldBlock`; `FinishResponse` stops at readable registration. Unix sockets cover order, framing, close and deadlines. Scripted writes cover interruption and backpressure. |
| Journal lifecycle | Strict Fjall append or exact refusal, snapshots and reopen. Workflow resume rejects `Cancelled`; the journal accepts it. `lifecycle::answer` requires the accepted compiled artifact, current Ask sequence and typed value (null, bool, i64 or finite float). The admitted artifact determines the `AskResume` slot. Eight guard failures preserve history. Old symbol records remain readable but cannot recover the original text. CLI answers still require a ticket. |
| LifecycleNetwork | Turmoil seed 83, both answer/cancel orders with and without first-write refusal, 25 events each. Compare partition, hold, lost reply, retry, competitor, every Fjall prefix and reopen. The append port injects the refusal. Progress assumes weakly fair delivery of the fixed schedule. UDP is a test transport. |
| TerminalCommands | Two cancel/kill commands, 18 outcomes and 44 ordered pairs. Check ownership, retention, byte overflow, append refusal, journal order and cleanup. Weakly fair service; volatile journal. |
| TaintLattice | Five labels; 1,395 joins, expressions, conditional appends, cell updates and refusals. |
| AskQueueAuthority | One run, two requests, two slots; four repeated-Ask and 28 action schedules. Check Unix replies, owner turns, storage failure and cancellation or kill with an outstanding ticket. Enqueue ACK is not a commit. |
| RecoveryInventory | 8,192 refusal masks, 10,368 raw seeds, 420 boundaries and 32 admission identities. Classifier inputs need not be reachable histories. |
| RegisteredDelivery | Reopen after execution, recovery enqueue, restore and reconciliation. Require one external effect and one completion envelope. |
| ShardOwnership / TimerCustody | Only queued work migrates. Three runs, two shards, FIFO capacity two. Four volatile timer schedules use capacity one and check shard-specific tokens, rollback, cancellation, early delivery and equal deadlines. |
| Admission / OwnedActivation | Check refusal, queued admission before ACK, injected flush faults, retry and duplicate. Two 12-operation traces at fixed time: recover a wait with a successor; refuse one without it. |
| NestedRepeatRetry | Two repeats of two iterations; compare tickets, charges and results at delayed retry and reissue across two reopens. An unrelated handler or backedge cannot authorize a failed action. |
| TimerAuthority | Two due waits, two FIFO slots; 53 traces from 22 states against volatile and strict journals. Successful writes assumed; no progress claim. |
| [StrictTimerRecovery](../specs/StrictTimerRecovery.tla) | Two reopens, one refused follow-up batch; [69 traces](../crates/vb_runtime/tests/fixtures/strict_timer_recovery.txt) from 33 states. Progress assumes fixed time, finite faults and weak fairness for timer service and recovery. |
| [WaitRecovery](../specs/WaitRecovery.tla) | Three optional reopens, two refusals, queue depth two. Compare 820 observable transitions with the independent wait model. |
| ShardReservations | Three run IDs and count, cost and step ceilings; 35 projected states. Reinstall local capacity before recovery. Shared quotas and overflow are separate checks. |
| QueueCrash | Groups of 1, 2, 1 rows; legal prefix lengths 0, 1, 3, 4. One writer, atomic durable commits, at most two crashes. Check limits 1 and 2 before commit, before retirement and after acknowledgement. |
| RetryJournal / ResumeStateMachine | [5,296 projected appends](../verification/retry-journal.md) against direct and queued writes. Resume permits ten operations; only live retries correspond to the model. Reopen is a separate Rust check. |
| PublicRelease | One candidate, up to two parents, four archives, at most one tag move. Compare 82 decisions with offline Git and archive checks. |

Run `bash scripts/check-runtime-models.sh` to compare TLC exports with the Rust fixtures. ActionBoundary permits two refusals each for scheduling, completion and failure. A refused schedule requires explicit resume. RecoveryReplay uses two keys and at most four entries. Scheduler progress assumes finite arrivals and fair service. None of these checks proves external effects.

For [bounded retry fuzzing](../fuzz/EXECUTE.md), keep the failing artifact and binary path.

## Replay and minimize

`cargo dst replay-network FILE` checks the captured event order, virtual times, decisions and journal without starting Turmoil. Failures print the archive path. Set `VB_DST_ARTIFACT_DIR` to keep successful traces too.

```sh
cargo dst schedule 6
cargo dst example > /tmp/vb-example.trace
cargo dst replay < /tmp/vb-example.trace
cargo dst minimize competing < /tmp/vb-example.trace > /tmp/vb-minimal.trace
cargo dst replay competing < /tmp/vb-minimal.trace
```

The last command must fail on the injected duplicate. Reduction preserves the first invariant, operation and mismatch class. For real Fjall use `example storage`, `replay storage` and `minimize storage` instead (128 operations and 128 reduction attempts maximum). Only synthetic replay accepts `sync_fail`.

```sh
VB_DST_SEED=0 VB_DST_CASES=512 VB_DST_ARTIFACT_DIR=/tmp/wait-sim \
  cargo test --locked -p vb_runtime --lib -- wait_sim_dst
cargo dst wait-sim-show /tmp/wait-sim/wait-sim-failure-73.trace
cargo dst wait-sim-replay /tmp/wait-sim/wait-sim-failure-73.trace
```

`wait-sim-replay` distinguishes reproduced, changed and absent failures (all nonzero). After repair, use `wait-sim-replay --fixed FILE` to require a clean replay matching the recorded expectation. The runner retains failing traces. Bounds: one shard and run, due waits, 24 operations plus 12 healing steps. At 128+ cases require six phases, 1,064 transitions and 11 fault classes.

`strict_timer_recovery.txt`: `F` fire, `X` fire then refuse the next batch, `R` reopen, `S` stale delivery. Suffix `1/G/2/H/0` means first wait pending/resolved, second pending/resolved, finished (10/11/14/15/18 rows). `strict_restart_matrix` also checks truncated prefixes. Seven rows can be a legal one-step tick: derive the successor from the workflow, never a lifecycle marker alone.

`commit_boundary_census` compares fresh recovery at each actual commit with uninterrupted execution. Check exact rows, charges, taints and fences, not just terminal status. At `handler_action_ask` row 15 the answer is durable; use the verified action receipt rather than dispatching again or reading a later overwrite of its slot.

Reopen is not process death. For the two-crash matrix run:

```sh
cargo test --locked -p vb_storage --lib queue::writer::crash_dst::replay_survives_second_crash -- --ignored --exact
```

The torn-tail test truncates a buffered batch after a synced record. Recheck the preallocated journal and trailer assumptions when upgrading Fjall 3.1.13. `scripts/check-wal-sync.sh` observes syscalls, not hardware durability. Neither test simulates arbitrary power loss.

## Check the collected results

Use a clean revision and identical toolchains. Shards cover seeded cases only. Keep the original job ID, revision, counts and seeds; seed ranges wrap modulo 2^64. Omit workers with no assignments in either stream.

```bash
export VB_DST_SEED=0 VB_DST_CASES=4096 VB_DST_WORKFLOW_SEED=0 VB_DST_WORKFLOW_CASES=64
revision=$(git rev-parse HEAD)
reports=$(mktemp -d)
printf '%s\n' "$revision" > "$reports/revision"
cargo dst plan 4 > "$reports/plan.json"
for worker in 0 1 2 3; do
    status=0
    cargo dst shard 4 "$worker" > "$reports/$worker.stdout" 2> "$reports/$worker.stderr" || status=$?
    printf '%s\n' "$status" > "$reports/$worker.status"
done
cargo dst verify-shards 4 "$revision" "$reports"
```

Keep stdout separate. Only the plan, revision, numbered stdout/status and optional stderr belong in the report directory. The verifier checks assignments and transcripts, not individual draws. Wait coverage is enforced live; archived verification relies on worker exit status. Run the fixed cases and mutation controls separately with `cargo dst verify`.

## Mutation and model checks

For a focused TLC run use `bash scripts/check-NAME-model.sh` with `control-inventory`, `ipc-authority`, `recovery-inventory`, `nested-repeat-retry`, `timer`, `strict-timer`, `wait-recovery`, `reservation`, `crash` or `public-release`. Retry uses `scripts/check-retry-models.sh`. A compiling mutant must fail for the expected reason; record unviable mutations separately.

```sh
bash scripts/check-veil-frame.sh
bash scripts/check-kani-frame.sh
bash scripts/check-flux-guards.sh
bash scripts/verify-verus.sh
bash scripts/check-verus-production-binding.sh "$PWD"
scripts/check-queue-verus-mutants.sh
scripts/check-queue-mutants.sh
scripts/check-crash-mutants.sh --wal-sync
VB_DST_CASES=4 cargo mutants --package vb_runtime -f crates/vb_runtime/src/shard/timer_wheel.rs --timeout 30 --cargo-arg=--test=timer_wheel_dst
```

`cargo dst inventory` checks dispatch and replays control, IPC and journal outcomes. Veil compares frame, journal and shard-owner decisions with TLC. Kani checks frame, workflow lifecycle, rearm, IPC headers, taint and retry predicates. Verus checks frame marks, event targets (022), recovery identity (023), stop eligibility and batch order (030), group selection (032), reservations (033), timer arithmetic (034), retry attempts (035), recovery flags (036), taint joins (037) and retry identity (038). Flux checks generation, capacity, rearm and retry guards. Assumed contracts do not prove the adapters, cleanup or Fjall.
