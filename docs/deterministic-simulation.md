# Deterministic simulation tests

Run the following from the checkout with the pinned Rust toolchain.

```sh
scripts/check-dst.sh
VB_DST_CASES=4096 scripts/check-dst.sh
VB_DST_SEED=73 VB_DST_CASES=1 scripts/check-dst.sh
```

The first command runs 128 consecutive runtime seeds starting at zero. The second expands
the campaign. The third replays seed 73. Record the Git revision with a failing seed.
Use the same test version for replay because adding a random draw changes later choices.
On assertion failure the harness prints the seed and draw count. Keep the entire capacity
loop when replaying the queue because the capacities share a stream.

For parallel workers, assign disjoint seed intervals. For example, four workers can each
set `VB_DST_CASES=1024` and start at 0, 1024, 2048 and 3072. Both settings take decimal
integers. Seeds wrap modulo 2^64. A campaign accepts 1 through 1,000,000 seeds.
The storage tests run their fixed domains on every invocation of the script.

## What each test checks

| Test | Schedule and independent check |
| --- | --- |
| Action queue | For each of ten capacities, force saturation and disconnection around 512 choices among submit, dequeue and receive. Compare ticket and warning order, remaining capacity and backpressure outcomes with two lists. |
| Timer wheel | Drive 256 operations on eight run IDs. Compare replacement, cancellation, generation and firing order with a stable insertion log, then drain. One Instant supplies the origin. All changes use virtual offsets. |
| Retry authority | Enumerate 512 masks over nine schedule fields. Require rejection of modified requests, retention of authority, one valid retry with a fresh fence, rejection of stale completion and idempotent duplicates. |
| Journal | Compare eight stored payloads against eight candidates at two sequence numbers through direct append and queued flush. Inject commit and persistence failures, check retained queue entries, then reopen Fjall and read both rows for each run. |

## Process crash recovery

The writer receives one row, an atomic pair and a final row. Its flush limit is
one. The pair must stay together even though it exceeds that limit. For each group
a child exits before commit, after commit before retirement, or after acknowledgement.
The parent checks the exit code and exact visible rows after reopening. It resubmits
all groups, checks each retry prefix, then reopens again.

The storage unit suite checks nine single crashes. The DST script also runs all 81
ordered pairs, including a second crash while replaying a committed group. Between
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

## Mutation and model checks

```sh
scripts/check-queue-mutants.sh
scripts/check-crash-mutants.sh
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-crash-model.sh
VB_DST_CASES=4 cargo mutants --package vb_runtime \
    -f crates/vb_runtime/src/shard/timer_wheel.rs \
    --timeout 30 --cargo-arg=--test=timer_wheel_dst
TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-retry-models.sh
scripts/verify-verus.sh
```

The queue runner requires Python 3 and copies the source into a temporary directory because cargo-mutants
27.1.0 skips the queue implementation inside `include!`. Count a compiling mutation
as detected only when the test catches it. Report unviable mutations separately.

The TLC runner uses Java and TLA+ tools 1.8.0. It runs both configurations of
RetryFSM and RetryJournal and checks that accepting every duplicate or ignoring the
action ID violates `AcceptedDuplicateMatchesStoredEvent`. The Rust journal matrix
uses 1 and 2 for the two action and attempt values labeled 0 and 1 in the model.
The comparison covers occupied keys with one event per retry batch. The two-row
setup, failed writes and reopen are separate Rust checks.

The Verus registry requires Verus and verusfmt. PO-VERUS-020 models the change to
failed and pending sets when one retry is consumed. It assumes the ticket matching
decision. Rust tests exercise that decision over the mask domain. These checks leave
full trace refinement between production Rust and the formal models open.
