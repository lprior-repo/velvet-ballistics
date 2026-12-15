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
The two storage tests run their full fixed domains on every invocation.

## What each test checks

| Test | Schedule and independent check |
| --- | --- |
| Action queue | For each of ten capacities, force saturation and disconnection around 512 choices among submit, dequeue and receive. Compare ticket and warning order, remaining capacity and backpressure outcomes with two lists. |
| Timer wheel | Drive 256 operations on eight run IDs. Compare replacement, cancellation, generation and firing order with a stable insertion log, then drain. One Instant supplies the origin. All changes use virtual offsets. |
| Retry authority | Enumerate 512 masks over nine schedule fields. Require rejection of modified requests, retention of authority, one valid retry with a fresh fence, rejection of stale completion and idempotent duplicates. |
| Journal | Compare eight stored payloads against eight candidates at two sequence numbers through direct append and queued flush. Inject commit and persistence failures, check retained queue entries, then reopen Fjall and read both rows for each run. |

The schedules run serially. Fjall uses real storage and the test injects selected failures
at existing hooks. A clean reopen exercises persistence after successful retry. It does
not simulate a power loss or schedule every OS thread.

## Mutation and model checks

```sh
scripts/check-queue-mutants.sh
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
