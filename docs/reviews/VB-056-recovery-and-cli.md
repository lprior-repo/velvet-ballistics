# VB-056: recovery, admission and CLI test review

Base: a6d576b8e. This review covers the integration delta through 8704d6283.

## CLI subprocesses

The positive status assertions in parts A and D still run, now with explicit
`--emit text` and default text respectively. The separate legacy JSON and
JSONL invocations require exit 2, empty stdout and the precise unsupported-flag
diagnostic. In part B the journaled AI context is decoded as YAML, with its
IR, suggestions and bad run ID checks retained. Both legacy flags must fail.
The early exits are not successful skip paths: the tempdir error arm and
`run_cli` launch/guard errors assert `forced_assertion_failure()`, which is
unconditionally false. The latter helper returns Some on successful launch.

Part E keeps the empty stdout, message prefix and usage assertions for text.
YAML and postcard require an exact decoded diagnostic (schema, kind, status
and message). Paired and independent uses of the retired step and value-file
flags must fail and leave the observed answer state unchanged after a tick.
All 133 integrated CLI tests passed after the five failing cases were repaired.

## Recovery and lowering

The snapshot cut law borrows both event vectors for the same equality so
that it can also compare raw and product seeds against the full replay.
A persisted mixed tail additionally checks retained, overwritten and default
cells. The manual workflow has one source step but two compiled nodes, both
named done: SetConst I64(0) writes slot zero and routes to Finish, which
returns that slot and ends. Changing the literal to one fails the check.

## Ticket validity and ordering

The fencing and lattice simulations now distinguish ingress rejection from
queued work. Forged fences, stale attempts and retired tickets must return
the specific preflight error, without queuing work. A result admitted behind
retirement must instead lose in FIFO order at tick time without changing the
retired journal. Rejected remains terminal despite a retry hint. Timeout must
exercise a retry, keeping sequence and provider key while advancing attempt
and fence; stopping short of exhaustion fails the check. All three 512-seed
simulations passed in the focused run. Incorrect timing and retry sequence
controls were rejected.
