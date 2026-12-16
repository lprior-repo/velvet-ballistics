# Deterministic simulation tests

Run the following from the checkout with the pinned Rust toolchain.

```sh
cargo dst
cargo dst release
VB_DST_SEED=73 VB_DST_CASES=1 VB_DST_WORKFLOW_CASES=1 cargo dst
```

The first command runs 128 consecutive runtime seeds starting at zero. The second expands
the campaign. The third replays seed 73. Save the first line of the log
with the results. It records the revision when available, starting seed and both
case counts. A dirty suffix indicates changes in the checked paths. Release
and shard runs reject a revision change between sampled checkpoints. Local
checks label a changed revision `UNCLEAN`. Edits reverted between samples
can go undetected. Keep the checkout fixed until the run finishes.
Use the same test version for replay because adding a random draw changes later choices.
On assertion failure the harness prints the seed and draw count. Keep the entire capacity
loop when replaying the queue because the capacities share a stream.

The Cargo alias runs a private Rust binary in `crates/workspace_tests/src/bin/dst`.
Moon's `verify-dst` uses the compatibility entry point `scripts/check-dst.sh`.
The runner requires named passing results even when Cargo exits successfully.
`cargo dst verify` runs the release campaign and the crash, retry, reservation
and timer models. It checks targeted Verus mutations and Rust mutations in
the queue and crash tests. Linux also runs the WAL sync check. Configure
Java, Verus and `TLA2TOOLS_JAR` first. Run the separate `cargo mutants` timer
sweep, full Verus registry and production binding audit under [Mutation and
model checks](#mutation-and-model-checks) for the remaining evidence.

## Distribute seed ranges

```sh
export VB_DST_CASES=4096 VB_DST_WORKFLOW_CASES=64
cargo dst plan 4
cargo dst shard 4 0
```

Run indices 0 through 3 in separate workers with the same environment.
The planner partitions runtime and strict workflow seeds independently.
Worker 1 starts its 1,024 runtime cases at 1,024 and its 16 workflow cases
at 16 when both bases are zero. Each range wraps at 2^64. Set
`VB_DST_WORKFLOW_SEED` to start the workflow stream independently for
`plan` and `shard`. Each worker can execute up to 1,000,000 runtime and
4,096 workflow seeds. Empty ranges are omitted and a wholly empty worker
returns an error. The JSON manifest describes assignments only. Keep the
logs from every worker and run the fixed crash, corruption, timer and IPC
cases once with `VB_DST_CASES=1 VB_DST_WORKFLOW_CASES=1 cargo dst check`.
Run `cargo dst verify` for the release campaign and mutation controls.

### Check the collected results

Run the following from a clean checkout with the same pinned Rust toolchain
on each worker. Use a fresh directory for each campaign. Keep the four
environment variables and the expected Git revision with the job request.
For the four-worker example above, a coordinator records the plan once.

```bash
export VB_DST_SEED=0 VB_DST_CASES=4096
export VB_DST_WORKFLOW_SEED=0 VB_DST_WORKFLOW_CASES=64
revision=$(git rev-parse HEAD)
reports=$(mktemp -d)
printf '%s\n' "$revision" > "$reports/revision"
cargo dst plan 4 > "$reports/plan.json"
```

Each worker writes its own files. In a distributed job, collect these files
alongside the coordinator's plan. The loop below runs all four workers locally.

```bash
for worker in 0 1 2 3
do
    status=0
    cargo dst shard 4 "$worker" > "$reports/$worker.stdout" \
        2> "$reports/$worker.stderr" || status=$?
    printf '%s\n' "$status" > "$reports/$worker.status"
done
cargo dst verify-shards 4 "$revision" "$reports"
```

Use the expected revision from the job request when verifying an archived
campaign. The verifier regenerates the plan from the requested counts and
seeds. It requires the exact plan, matching clean revisions, a successful
exit status and complete passing groups in stdout for each nonempty
assignment (three runtime binaries and the workflow tests, as applicable).
Workers enforce wait simulation coverage live. Those results go to stderr,
so archived verification relies on the worker's exit status for them.
Do not combine standard output with Cargo's diagnostic stream. Only the
numbered files shown above, the revision and the plan belong in this
directory. Diagnostics are optional. If the worker count exceeds both
case counts, omit workers assigned no cases.

A passing report establishes consistency between the assignments and
the collected test logs. It cannot establish which loop iterations ran
inside a test or distinguish two executions with identical inputs and
logs. Retain the job's own run ID and the original logs for that purpose.

## Replay and minimize

```sh
cargo dst schedule 6
cargo dst example > /tmp/vb-example.trace
cargo dst replay < /tmp/vb-example.trace
cargo dst minimize competing < /tmp/vb-example.trace > /tmp/vb-minimal.trace
cargo dst replay competing < /tmp/vb-minimal.trace
```

The last command should exit unsuccessfully on the injected duplicate write.
The reducer preserves the first failed invariant, operation and mismatch class.
It repeats candidate failures and rejects traces that lose a prerequisite.
The replay format belongs to the test tool and never enters serialized V1 events.

`schedule` enumerates 24 permutations of cancellation, completion, a lost
reply and restart in a virtual-clock model. The default trace uses a synthetic
queue. `dst_races` checks both delivery orders at three delays with the
shared scheduling driver, real runtime and a volatile journal. Four more
histories keep two workflows live on one shard. The surviving workflow must
retain its entire frame, action ticket and reservations through stale and
wrong-fence completions. Each history runs twice.
`dst_lostack` restarts five storage workers, withholds a report, rejects a
conflicting retry and checks identical redelivery. A separate Rust model
predicts queue observations, client reports and durable prefixes, including
the encoded record bytes. The workers follow fixed schedules.
### Deadline and restart tests

Rust unit tests pin wall time and monotonic time separately for synchronous
runtime operations. The IPC reactor has its own scoped monotonic clock. Both
overrides compile only in tests. There is no shared virtual network, disk or
process clock. The following fixed histories run in every full campaign.

* Submit two waits in reverse run order. At 9 ms neither may resolve. At 10 ms
  the lower ID resolves first unless a command takes the tick. Compare both
  cancellation orders and reject early, stale and duplicate deliveries.
* Deliver two zero-delay waits at one instant. Cancel and resubmit the same
  ID, then exercise reuse after a pending submission moves between shards.
  Runtime-issued volatile timer generations advance past retired generations.
  Each shard has a disjoint range within a runtime. The public low-level
  insertion API still accepts caller-selected identities. A manual jump
  reserves one of at most `max_active_runs` exceptional IDs until the shard
  catches up. Callers must keep replacement identities fresh.
* Stop a failed action with a retry due at Unix time 1,100 ms. Reopen the
  journal at elapsed time 20 ms with normal, rewound, due or overdue wall time.
  Refuse a missing wall clock or a time before submission without enqueuing
  work. Verify the persisted deadline plus the one-millisecond guard, then
  advance only the monotonic clock to the exact delivery instant. Retry events
  retain their sequence-based identity even for a volatile journal.
* Drive two real Unix clients through a fragmented request and a spurious
  wakeup. Check both service and eviction at equality, including reconnect
  with a new client token. A separate test decodes IPC frames directly, rejects
  invalid requests, discards volatile state before execution and before flush,
  then redelivers the same request. It compares all ten journal rows, retained
  input, result and terminal recovery across a fresh Fjall open. These drops
  model lost process state. They do not simulate power loss.

### Timer model and executable checks

`scripts/check-timer-model.sh` runs TLC on two already-due waits for one
run with a FIFO of up to two deliveries. The Rust exporter checks the graph
and regenerates the shortest path to the source of each transition plus
that transition. It compares all 53 traces from 22 states with
`crates/vb_runtime/tests/fixtures/timer_authority.txt`. The runtime test
replays the 216 operations once with a volatile journal and once with strict
Fjall storage. It compares enqueue and dispatch outcomes, queue depth,
resolution history, timer identity and completion. A separate FIFO predicts
delivery order. The test drains each remaining suffix and compares the
complete event history before and after reopening each strict journal.

Separate Rust tests reopen a new runtime at three durable boundaries. The
first and second schedules restore the original pending token. Refusing
the second schedule leaves only the first resolution durable. Recovery
must advance to the second wait and charge each executed step once. In
each case a stale first token must leave the second wait intact. Removing
scalar wait replay must reproduce the stale pending timer failure.

The replay driver checks the matching schedule, run, step, attempt, event
sequence and numeric deadline. These tests use a pinned, input-free scalar
workflow with two consecutive `WaitUntil` steps. An active prefix must reject
a missing schedule or malformed resolution. Cancelled, killed and failed
runs retain the summary path, including its handling of unreadable slots.
A separate `Ask` workflow checks a dynamic numeric deadline and rejects
a boolean answer in the replayed history. These tests simulate loss of
runtime state after committed writes and a refused batch. They do not
model torn writes or power loss.

PO-VERUS-034 checks the production generation arithmetic and comparison
for all u64 inputs, including exhaustion. It proves stale rejection after
a volatile rearm given the previous generation. For durable timers, the
caller supplies the journal cursor and the number of events preceding the
schedule in its batch. If their sum equals the persisted schedule sequence,
live and recovered generations agree. A later sequence yields a newer
generation or an overflow error. The proof assumes correct inputs. It does
not cover shard ranges, storage, recovery control flow, migration or clocks.
The TLC model assumes successful journal writes and makes no progress claim.
The negative controls cover generation reuse, stale enqueue and dispatch,
automatic expiry bypassing queued work, early retry and late idle eviction.

### Cold timer recovery

`scripts/check-strict-timer-model.sh` runs TLC on
[`StrictTimerRecovery`](../specs/StrictTimerRecovery.tla). The model
starts after the first schedule commits. The live frame follows timer
commands. Recovery derives the frame from journal rows alone. TLC checks
that these agree at every legal boundary and that history stays append-only.

The run can reopen twice. At most one follow-up batch can be refused
after a successful resolution. That refusal leaves the resolution durable.
The next operation must reopen. Under weak fairness for servicing due
timers and recovering a paused run, the model eventually stays finished.
This claim assumes finite faults and a fixed clock. The model excludes
concurrent commands, manual resume, cancellation and torn storage writes.

| Trace suffix | Committed rows | Program counter | Executed steps | Timer generation |
|---|---:|---:|---:|---:|
| 1 | 9 | 1 | 2 | 9 |
| G | 10 | 2 | 2 | None |
| 2 | 12 | 2 | 3 | 12 |
| H | 13 | 3 | 3 | None |
| 0 | 16 | 3 | 4 | None |

The [fixture](../crates/vb_runtime/tests/fixtures/strict_timer_recovery.txt)
uses two-character commands. The first character selects a fire (`F`),
a fire followed by batch refusal (`X`), a cold reopen (`R`) or a stale
delivery (`S`). The second character names the expected boundary above.
For example, `F2 XH R0` fires the first wait, refuses the finish batch
after resolving the second wait, then reopens and finishes.

The Rust projector checks each state's successor set and emits a shortest
prefix plus one transition for every edge. The 33 states produce 69 traces
with 247 operations including 90 reopens. The strict runtime test compares
journal rows, replayed frame, live step charges, timer token and completion
counts. Each reopen drops the owner and starts a new one on the same Fjall
directory. These traces exercise the bounded safety properties. The
liveness result comes from TLC.

### Wait simulation beyond the model bounds

The `wait_sim_dst` tests drive the same two-wait workflow on a strict
runtime with a real Fjall directory, and compare every step with a
reference model written as plain Rust data. The model makes no call into
the runtime, storage or core crates. Schedules use seven operations:
`Submit`, `Tick`, `FireFirst`, `FireSecond`, `ArmRefusal`,
`ArmFinishRefusal` and `Reopen`. `Reopen` drops the runtime and the journal
handle and recovers from the directory. The two arm operations refuse the
next batch that schedules the second wait or finishes the run.

After each operation the driver compares the outcome, program counter,
executed steps, pending timer and durable boundary rows with the model.
It also checks that sequence numbers stay contiguous, that history only
grows, that a rejected delivery appends nothing and that executed steps
never decrease. A fault-free suffix must then finish the run.

```bash
VB_DST_SEED=0 VB_DST_CASES=512 VB_DST_ARTIFACT_DIR=/tmp/wait-sim \
  cargo test --locked -p vb_runtime --lib -- wait_sim_dst
cargo dst wait-sim-show /tmp/wait-sim/wait-sim-failure-73.trace
cargo dst wait-sim-replay /tmp/wait-sim/wait-sim-failure-73.trace
```

Direct Cargo tests write to `VB_DST_ARTIFACT_DIR` itself. The DST runner
creates a fresh subdirectory there, or under the system temporary directory
by default. A failing test or invalid coverage report keeps that directory
and prints its path. Use the reported trace path for replay. A successful
run removes only its own temporary subdirectory.

The first cases in each invocation replay a fixed plan that reaches every
model transition. Later cases come from the seed alone. Seed ranges wrap
from `u64::MAX` to zero, matching the shard planner. The model has six
durable phases, 1,064 reachable transitions and 11 fault classes. A
campaign of 128 or more cases fails unless all of them ran against the
runtime. The campaign also fails if the coverage line is missing or a
failure trace exists. A failure trace records the revision, seed,
configuration, minimized operations, first divergence, expected state and
actual state. A schedule has up to 24 generated operations and up to 12
additional operations during fault-free recovery. A divergence in that
suffix records the actual recovery operations through the failure.
Sixteen seeds past the fixed plan run twice and must produce identical
histories.
All schedules of up to three operations after `Submit` run exhaustively.

This simulation has no bound on reopens or refusals within a schedule and
includes queued duplicate deliveries. `StrictTimerRecovery` stops at two
reopens and one refusal. [`WaitRecovery`](../specs/WaitRecovery.tla) is a
second bounded TLC model with three optional reopens, two refusals and a
command queue of two. `scripts/check-wait-recovery-model.sh` checks it and
regenerates its 820 observable transitions.
`wait_sim_dst_agrees_with_wait_recovery_model` compares those transitions
with the reference model and pins every line that does not agree.

### What the wait fault model covers

The simulated faults are a refused batch append, loss of all process state
between two commits, and stale, duplicate or early-queued timer deliveries.
Time is pinned, so every wait is already due. One run executes on one
shard.

The simulation does not inject torn writes, partial batches, media
corruption, I/O delays, clock movement, cancellation, migration or
concurrent runs. Other tests in this guide cover torn tails, process
crashes and two-run queues separately. External side effects are absent
from this workflow, so the simulation says nothing about action delivery.

`strict_restart_matrix` covers what the simulation leaves out for this
workflow. It checks the commit boundaries (4, 9, 10, 12, 13 and 16 rows),
three reopens at each boundary, recovered slot values and taints, and
every truncated prefix of the finished history.

### Incomplete step histories

At the matrix's usual tick budget, cutting a strict batch at seven rows
leaves `StepSucceeded` as the last row. With `step_budget_per_tick = 1`,
a normal tick commits exactly those seven rows. The live frame has
advanced to step 1, but the summary alone points at step 0.
`strict_restart_matrix_replays_ambiguous_one_step_budget_cut` compares
the real commit with the injected prefix. Scalar replay checks the
receipts against the compiled workflow and reconstructs step 1 with
one step charged. The test reopens twice and compares the finished
journal with uninterrupted execution. A variant includes `RunResumed`.

Gate approvals also need the successor. The bound-gate tests stop after
step 15 and check that approval starts step 16, both live and after a
cold reopen. A gate or lifecycle marker alone cannot establish the next
step. If only a summary is available and it still points at a succeeded
step without a suspension, recovery refuses with `missing_step_successor`.
The restart matrix checks that an unrelated answer cannot authorize a
restart, install a run or append rows.

`ipc_replays_success_after_input_cut` submits an expression through IPC,
commits its first step and reopens Fjall. The replay checks the admitted
input digest and the declared taint before evaluating the expression.
The test verifies input 41, result 42 and one finish. It also tries a
different input value and a different taint. Both must fail replay.

### Recovery at every commit boundary

`commit_boundary_census` asks one question of twelve workflow shapes: can
the run recover from a crash after any commit? Each shape first runs
uninterrupted through a journal that records the durable length after every
commit. For each of those lengths the test seeds a fresh Fjall directory
with that prefix, recovers, delivers the same answers, completions and timer
fires, and requires the finished history to match the uninterrupted one.

| Shape | Plan | Commit lengths |
|---|---|---|
| `ask` | constant, ask, finish | 4, 9, 12, 17 |
| `action` | constant, action, finish | 4, 9, 10, 13 |
| `wait_action` | constant, wait, action, finish | 4, 9, 10, 12, 13, 16 |
| `retry` | action that fails once and succeeds on retry | 4, 9, 11, 14, 15, 18 |
| `repeat` | two-iteration loop | 4, 15, 23 |
| `pure` | constant, copy, finish | 4, 13 |
| `input_action` | action with an input slot | 4, 6, 7, 10 |
| `input_ask` | ask with an input slot | 4, 6, 9, 14 |
| `input_wait` | wait with an input slot | 4, 9, 10, 13 |
| `handler_action` | action with an unused error handler | 4, 9, 10, 13 |
| `ask_deadline` | ask with a deadline, answered in time | 4, 12, 15, 20 |
| `handler_action_ask` | action with an unused error handler, then an ask | 4, 9, 10, 12, 15, 20 |

Seeded crash chains reopen one directory at several boundaries in turn.

At `dd6ba1a5` five shapes failed at a legal commit boundary: `retry`,
`input_action`, `input_wait`, `handler_action` and `ask_deadline`. In each,
the journal ended at a completed action, a resolved wait or an answered
ask, and the batch that starts the next step had not committed. Recovery
restarted the finished step and failed the run. `input_wait` instead
reported a pending timer and could not resume. These plans are outside
scalar replay, so the summary path left the program counter on the finished
step. Recovery now continues at that step's unconditional successor.

The census also found that the attempt after a recovered retry timer reused
the failed attempt's fencing token. Recovery now restores the counter from
the failed ticket.

### Step accounting after recovery

Until `c7e06d09`, summary-path recovery did not restore the per-run
counters. After a recovery at a pending ask, action or wait, the live frame
had an executed count of 0 and a parallel limit of 65,535. The step budget
restarted, and the next action reused sequence number 0. A retry scheduled
after such a recovery carried a checkpoint and an idempotency key that a
later recovery rejected, so 13 of the 32 default seeded retry chains could
not survive a second crash.

Recovery now keeps the counters in two ways.

- Engine replay also runs for input plans at pending cuts and for plans with
  an ask, timed or not. The replayed frame carries the engine's own count.
  The summary path recovered these histories before, so a history that
  replay refuses stays on the summary path.
- A frame the summary path hydrates gets the parallel limit from the plan
  and the greatest executed count the journal proves. A first-attempt action
  ticket carries the count at dispatch, and its completion adds one. A
  pending or just-resolved ask or timed wait adds one in a plan without
  parallel branches. A delayed retry that succeeds adds its action charge
  using the original dispatch sequence.

The second rule is exact when the journal ends at an action ticket, at its
completion, or at an ask or wait that directly follows one. Pure steps
charged after the last ticket leave no durable count, so there the restored
value is a lower bound. No census shape covers that case.

Three tests assert the corrected behaviour:
`commit_boundary_census_recovered_step_accounting` compares the recovered
frame with the uninterrupted one at every nonterminal boundary of all twelve
shapes. A refusal or a failed tick fails the test.
`commit_boundary_census_retry_exact_rows_match_reference` requires
every row written after recovery to equal the reference, and
`commit_boundary_census_retry_seeded_crash_chains` requires all seeded
retry chains to finish.

### Recovery after a successful action and an answered ask

The `handler_action_ask` workflow declares an error handler. Its action
succeeds and the next step asks a question. At row 15 the answer is
durable, but the continuation has yet to run. Summary replay used to
stop at the action because it could not reproduce the external result.

For this history, scalar replay checks the dispatch and completion before
restoring the result. The census compares the complete journal with an
uninterrupted run at each nonterminal commit. A second case checks the
recovered frame before the first tick. The action result must still be
secret, the answer must be clean and execution must resume at step 3.
The receipt test rejects a missing completion or a changed fencing token,
output slot, or value digest. On the summary path, replay uses the action's
verified value and taint rather than the slot's final contents. The census
checks the answered-ask commit on that path after a delayed retry.

### Two-run queue replay

The mixed-run trace keeps the three atomic groups from `specs/QueueCrash.tla`. The following table maps its one-based rows to journal keys and shows the only legal durable prefixes. Each pair is a run ID and an event sequence number.

| Committed groups | Newly committed model rows | Newly committed keys | Run 73 length | Run 74 length |
|---|---|---|---|---|
| 0 | none | none | 0 | 0 |
| 1 | 1 | (73, 0) | 1 | 0 |
| 2 | 2 and 3 | (74, 0) and (73, 1) | 2 | 1 |
| 3 | 4 | (74, 1) | 2 | 2 |

`AtomicPrefix` and `NoDuplicates` exclude half of the mixed pair and repeated rows. `PrefixMonotonic` rules out rollback across crashes. `AcknowledgedRowsCommitted` covers the writer's retirement cursor. A client can still miss a reply after retirement. The client ledger in `dst_lostack.rs` checks that separate failure mode for one run.

PO-VERUS-032 in `verification/verus/queue_crash.rs` connects production `select_group` at target one to `commit`. The `retire` and `restart` lemmas preserve `valid` for the zero-based boundaries `[0, 1, 3, 4]`. The additional `mixed_run_projection` lemma proves that the four logical keys are distinct, each run has the indicated prefix and every retired row belongs to the durable set.

The table describes durable states. QueueCrash permits up to two crashes
and restarts the writer at the first group. The Verus restart lemma
also resets the writer to the first group. The Rust example performs three orderly reopens and keeps the
client's acknowledgement count. It resends only the outstanding suffix.
Each operation checks decoded rows, queued counts, high-water marks and
client progress. A retry can report two rows written while inserting zero
new keys. The proof assumes immutable rows and atomic durable commits.
It does not establish byte encoding, physical write order or client delivery.

```sh
cargo dst example storage > /tmp/vb-storage.trace
cargo dst replay storage < /tmp/vb-storage.trace
```

The header `storage-v1 runs73+74-groups121 empty` selects this fixture.
A trace can contain at most 128 operations. Reduction allows up to 128 replay attempts. Each attempt opens a fresh temporary Fjall journal.
Only the synthetic backend accepts `sync_fail`. The private storage tests
cover injected persistence failures separately. The campaign enumerates
16 combinations of three restart positions and a lost mixed-group reply.

If replay reports an invariant failure, run
`cargo dst minimize storage < /tmp/vb-storage.trace > /tmp/vb-reduced.trace`.
The reducer rejects passing traces and propagates backend errors.
`scripts/check-crash-mutants.sh` builds a private copy that refuses
identical redelivery. Both the original and the reduced six-operation
trace must hit the same refusal at run 74, sequence 0. The original
writer must pass both traces.

## What each test checks

| Test | Schedule and independent check |
| --- | --- |
| Workspace boundaries | Run deterministic YAML, expression, compiler, validation and HTTP input checks, IPC partial writes, CLI process recovery and seeded fuzz round trips alongside the core, runtime, storage and workspace simulations. |
| Strict workflow | Compile and admit a workflow, supply a seeded action result, then compare uninterrupted execution with recovery after durable completion or interrupted resume. Copy the recovered output to a distinct result slot and check ticket identity, value, taint and terminal replay. The interruption is an injected append error in the same process. |
| VOPR | Run the existing runtime fencing, cancellation and taint simulations plus multi-run recovery, codec, corruption and fresh-database checks. |
| Action queue | For each of ten capacities, force saturation and disconnection around 512 choices among submit, dequeue and receive. Compare ticket and warning order, remaining capacity and backpressure outcomes with two lists. |
| Shard reservations | Admit two pending actions, refuse a tighter capacity and a third action, release one and retry. Generate 64 more changes to the step limit or the four run IDs. Compare all 24 usage counters to independent checked products of the fixture budget and live count after each command. Verify per-run ownership and drain. |
| Timer wheel | Drive 256 operations on eight run IDs. Compare replacement, cancellation, generation and firing order with a stable insertion log, then drain. One Instant supplies the origin. All changes use virtual offsets. |
| Retry authority | Enumerate 512 masks over nine schedule fields. Require rejection of modified requests, retention of authority, one valid retry with a fresh fence, rejection of stale completion and idempotent duplicates. |
| Competing writers | Stage a batch and pause it while a direct append, another batch or a queue claims one or three keys. Across 12 schedules, require the lowest conflicting key, no partial writes and the winning records after reopen. With a poisoned writer lock, both queue flush modes must keep reservations and leave the journal unchanged. |
| Journal | Compare eight stored payloads against eight candidates at two sequence numbers through direct append and queued flush. Inject commit and persistence failures, check retained queue entries, then reopen Fjall and read both rows for each run. |

## Shard capacity and recovery

For a multi-shard runtime call `Runtime::set_shard_aggregate_capacity` for
each zero-based shard ID before accepting work. `Runtime::shard_status`
reports the ceiling and active reservations. Queued submissions and recovery
requests are checked against the destination shard at dispatch, including
after migration. A refusal consumes that command and rolls back its queued
cost charge. Retry the refused command explicitly after making room.
For recovery, use `recover_and_resume` again with the original run ID.

The migration regression moves a pending submission to a shard with no room,
checks the exact rejection and refund, then migrates a fresh submission and
raises the destination limit before dispatch. The cold recovery test closes
and reopens a strict Fjall journal with a pending action. It first refuses
the cost and step budgets separately, checks the durable prefix and both
ledgers, then admits at the exact limit. Cancellation must abandon the same
ticket and release the local and shared charges.

Use `ShardConfig::build_with_aggregate_capacity` for a new shard or
`Shard::set_aggregate_capacity` for one with a custom journal. Set the
capacity again before recovering into a fresh shard. New shards default to
no additional aggregate ceiling. Once configured, the shard rejects
admissions without budgets. Lowering capacity below usage leaves the
existing limit in place.

`ShardStatus::active_usage` tracks reserved budgets. A queued submission can
already hold a scalar cost charge before it owns an aggregate reservation.
Graceful shutdown can release budgets while run state is still available
for inspection. Shared tenant and global cost limits remain a separate
setting through `set_resource_quotas`.

The seeded histories use identical budgets and vary the executable step
ceiling. The bounded ShardReservations model varies costs and steps by run,
with three run IDs and limits on count, cost and steps. The model assumes
the same capacity is reinstalled after restart. A mutant that resets this
limit to the widest setting must violate `RestartPreservesCapacity`.
Shared quotas and arithmetic
overflow are outside its scope.

The reservation runner also checks a second configuration for comparison
with Rust. All three workflows reserve 32,768 executable steps each. Retry
limits of zero, one and two produce costs of one, two and three. The model
uses one unit per 32,768 steps. The runner projects TLC's state graph onto
35 combinations of live runs and configured limits. It checks the result
against `crates/vb_runtime/tests/fixtures/shard_reservations.txt`.

Rust rebuilds the shard from each row and tries 105 submissions, 35 releases
and 280 capacity changes in total. It checks run ownership, usage, capacity
and refusal details. The projection combines submission with successful
persistence. A missing accepted edge implies rejection. TLC groups refusal
causes together, so the Rust checks supply the specific error expectations.
The exporter also checks that a direct `Recover` edge exists exactly when
the corresponding admission mask allows the request. It checks all seven
nonempty subsets of durable admissions, with other runs still new, and
rechecks each reachable state after refusal. A negative control redirects
one recovery edge while keeping the graph size fixed.

The Rust recovery matrix persists a pending ticket for each durable run,
closes Fjall, and reopens the journal for each probe. It restores the
specified owners before trying the candidate. Across the 35 rows, 107
recoveries must succeed and 75 must return an exact quota error. Each
check compares the live owners, cost, count, steps, tickets, retained inputs
and journal events. A further 66 cases close and reopen the journal during
partial recovery and check for empty live ownership with the durable data
intact. These are orderly closes, separate from the process crash matrix.
The comparison excludes states with failed persistence or released runs.

## Process crash recovery

The writer receives one row, an atomic pair and a final row. At limit one,
the pair must stay together despite exceeding the limit. At limit two, the writer
must defer the pair until it can fit. Both limits produce one group per commit,
so they share the same TLC prefix table. For each group
a child exits before commit, after commit before retirement, or after acknowledgement.
The parent checks the exit code and exact visible rows after reopening. It resubmits
all groups, checks each retry prefix, then reopens again. The tests check
written and drained counts and remaining byte reservations. A separate
nine-row test exercises combined groups at limits one through four.

The storage unit suite checks nine single crashes per limit (18 total).
The DST script also runs 81 ordered pairs per limit (162 total), including a second crash while replaying a committed group. Between
crashes the parent opens and closes the recovered journal. Run the pairs alone with

```sh
cargo test --locked -p vb_storage --lib queue::writer::crash_dst::replay_survives_second_crash -- --ignored --exact
```

The QueueCrash model represents four keys as rows 1 through 4, corresponding to
Rust sequence numbers 0 through 3. The model runner traverses TLC's DOT graph and
compares its output to `crates/vb_storage/src/queue/writer/crash_prefixes.txt`.
Rows use the group and boundary order above. Each first digit gives the recovered
row count for that cut. The remaining nine digits give the counts for each second
cut. Rust compares these values against an independent prefix calculation and
the full records returned by Fjall.

These tests simulate process death at fixed boundaries with a single writer.
The model assumes atomic, durable commits. Power loss, termination inside Fjall,
a crash during the initial reopen and arbitrary thread schedules remain outside
this coverage. The Verus registry does not prove the durable flush path.

## Torn journal tails

The byte-offset test uses a fresh temporary database per case. A child flushes
one durable record and then an atomic pair using buffer persistence. After the child
exits, the parent keeps each possible prefix of the buffered batch in turn. It
preserves the synced bytes and removes the remainder of the file. Fjall must recover
only the first row unless the entire pair survived. The test retries all groups
and reopens the store to check for missing or duplicate events.

This fault model covers a lost suffix of one buffered write. It depends on Fjall
3.1.13's single preallocated journal and trailer encoding. Recheck those assumptions
when upgrading Fjall. It excludes arbitrary sector reordering and device failures.

On Linux with `strace`, run `scripts/check-wal-sync.sh` to verify
a successful fsync of the fixture's journal after the first write and before
the buffered batch. The trace observes system calls. It cannot establish that a
physical storage device honors them. With GNU grep, use
`scripts/check-crash-mutants.sh --wal-sync` to run the split-group and
overflush mutations and then verify that replacing SyncAll with Buffer is detected even
when every byte reaches the OS.

## Bounded runtime models

Run the four baselines independently with
`TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-runtime-models.sh`.
Moon's `verify-dst-models` task and `cargo dst verify` also run them. The
script checks the exact configuration, completion and state counts. TLC
can explore a graph successfully even when a configuration selects no
properties. Each configuration names the safety and progress checks it uses.

| Model | Bounded scope | Distinct states |
|---|---|---:|
| AttemptTracking | Two runs, two steps, three attempts and six events. Check a completion against its own prefix, preserve pending tickets on stale deliveries and check monotonic retry counters. | 1,877 |
| RecoveryReplay | One run, two keys, one attempt and up to four journal entries. Check replay order, duplicate suppression, rejection and progress across 4,680 nonempty histories. | 18,297 |
| ShardOwnership | Two runs and three shards. Check routing custody of queued submissions, atomic transfer or successful rollback, and stable ownership after activation. | 127 |
| ShardScheduler | Two shards with two queue slots each and five accepted commands. Check FIFO processing, ordered quiescence and custody of the pending tail behind a shutdown command. | 1,585 |

These models check their own transitions. The Rust implementation has
separate tests. The four models have no trace projector into Rust.
Recovery checks the action replay tracker and makes no guarantee about
external side effects. Its progress property assumes weak fairness of
the next enabled step. Attempt tracking covers immediate retries without
failure handlers. Ownership covers distinct pending submissions. It omits
the refusal of migration when a queued command names a resident run.
Scheduler progress assumes finite arrivals and weak fairness for
ticks and draining. The model excludes dispatch failures and queue refills.
A stopped shard may retain work behind an explicit shutdown command.

## Mutation and model checks

```sh
scripts/check-queue-mutants.sh
scripts/check-crash-mutants.sh
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-crash-model.sh
VB_DST_CASES=4 cargo mutants --package vb_runtime \
    -f crates/vb_runtime/src/shard/timer_wheel.rs \
    --timeout 30 --cargo-arg=--test=timer_wheel_dst
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-retry-models.sh
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-reservation-model.sh
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-timer-model.sh
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-strict-timer-model.sh
bash scripts/verify-verus.sh
bash scripts/check-verus-production-binding.sh "$PWD"
scripts/check-queue-verus-mutants.sh
```

The queue runner copies the source into a temporary directory because cargo-mutants
27.1.0 skips the queue implementation inside `include!`. Count a compiling mutation
as detected only when the test catches it. Report unviable mutations separately.

The model runners use Java and TLA+ tools 1.8.0. The crash model runner also
uses Rust to regenerate the prefix table and checks five mutations covering
split groups, duplicates, lost rows, premature acknowledgement and stalled restart.

`scripts/check-retry-models.sh` runs both configurations of
RetryFSM and RetryJournal. The [RetryJournal replay](../verification/retry-journal.md)
compares 5,296 projected appends with production Fjall storage and the queue. The script pins the five normalized configurations and
their graph counts, rejects retry after exhaustion and checks that removing
fairness breaks eventual progress. Accepting every duplicate or ignoring the
action ID violates `AcceptedDuplicateMatchesStoredEvent`. The Rust journal matrix
uses 1 and 2 for the two action and attempt values labeled 0 and 1 in the model.
The original Rust matrix covers occupied keys with one event per retry batch. The projection also covers empty keys and sparse histories. The two-row
setup, failed writes and reopen are separate Rust checks.

The same script checks ResumeStateMachine with room for ten operations.
That covers a start, two failed resumes and a successful live retry even
when both failures occur after the resume marker. `JournalMatchesLog`
compares durable markers with the successful operations in the log. A
mutation that writes a marker on append refusal must violate this invariant.
Rust exercises all four ordered pairs of refusal points, then retries
either live or after reopening the journal. Only the live path corresponds
to the modeled resume operation. Recovery after reopening is a separate check.

Install Verus, its matching Rust toolchain, verusfmt, ripgrep and Perl.
Run `cargo fetch --locked` before the offline native verification build.
In a source archive without Git metadata, pass the root explicitly with
`bash scripts/check-verus-production-binding.sh "$PWD"`.

PO-VERUS-032 verifies the
production `select_group` body for overflow, queue bounds and batch limits.
For the crash harness target of one, it connects selection of the whole
first group to a proof of durable key membership and acknowledgement
coverage. The binding audit runs Verus and checks the writer source. The
mutation script exercises the oversized first group, aliased run keys,
redirected modules, a changed batch limit, shadowed length, an inverted
empty-batch guard and a commit call enabled only during tests.

The proof assumes correct group spans, fixed boundaries, one writer, atomic
durable commits and persistence across restart. Its set model omits order,
multiplicity and the sequencing of commit before retirement. The TLA+ model
checks order and multiplicity and requires commit before retirement in its
transition relation. This does not prove the Rust sequencing. The source checks depend on Rust formatting and
do not verify the entire writer loop.

PO-VERUS-033 verifies the common production `u64` helpers used by the 24
additive counters. A single-counter model proves that
a refused reservation preserves usage and releasing an accepted reservation
restores the initial value. It assumes that callers supply the right fields
and publish only successful updates. The
`aggregate_usage_dimensions` tests exercise each field independently.
The shard simulation checks representative budgets through admission and release.

PO-VERUS-020 models the change to
failed and pending sets when one retry is consumed. It assumes the ticket matching
decision. Legacy scheduling blocks a resolved action. Ticketed scheduling
can consume an authorized retry before testing resolution.

The workspace test `retry_tracker_differential` compiles the production
tracker source and the executable mirror imported by the proof. It checks
each against expected results for 512 field masks, two ways of computing
keys, two peer identities and two dispatch orders. These 4,096 cases
include deliberately repeated inputs. Separate tests check exhausted retries,
cross-run substitution and all 25 pairs of completion taints. A tracker belongs
to one run. Overlapping keys within it test storage behavior, not workflow
scheduler reachability.

Both trackers share the timer and key validators. Agreement cannot establish
the correctness of those dependencies or full trace refinement between
production Rust and the formal models.
