# Binary IPC

The fastest control path is direct in-process Rust API. IPC exists for external local processes and must remain binary.

A lost submit response leaves the admission outcome unknown. Retrying the same run ID returns a v1 `RuntimeError` with a `0x2004: ` prefix when the ID is already admitted, even after a terminal run and service restart. A fresh ID can instead receive `0x2003: ` for an active-run capacity refusal.

## Current Scope

`vb-ipc` currently exposes bounded in-memory ingress:

```text
MemoryIngress
IngressFrame
BoundedPayload
MaxPayloadBytes
QueueCapacity
```

Producers use `try_submit`. Full queues return `IpcError::Full`. Empty receives return `Ok(None)`.

## Frame Contract

`IngressFrame` carries:

```text
RunId
WorkflowDigest
bounded bytes payload
```

The default maximum payload is 1 MiB. Payload parsing and input-slot mapping are cold boundary work.

## Wire Frame

Production `vb-ipc` uses a fixed 24-byte little-endian header. It is separate
from the 60-byte storage record envelope and therefore has no storage-envelope
BLAKE3 digest or CRC32C fields.

```text
magic:       u32 = 0x56424C54
version:     u16
command:     u16
flags:       u16
reserved:    u16 = 0
correlation: u64
payload_len: u32
payload:     postcard bytes
```

## Answering an Ask

Ask authority identifies one occurrence, not just a step or slot. Send
`InspectPendingAsk` over the live server socket with the run ID. Its read-only
`PendingAsk` response carries the run, Ask step, answer slot, and the sequence
of the `AskScheduled` record (`boundary_seq`). `NoPendingAsk` means there is
no answerable Ask for that run at the time of inspection.

| v1 frame command (flags = 0) | Postcard `IpcPayload` variant | Body, in order |
| --- | --- | --- |
| `InspectPendingAsk` (19) | `InspectPendingAsk` (tag 15) | `run_id: RunId` |
| `AnswerAsk` (6) | `AnswerAskBound` (tag 14) | `run_id: RunId`, `ticket: u64`, `boundary_seq: u64`, `answer: Vec<u8>`, `taint: Option<Taint>` |

The query returns `PendingAsk` (response tag 15; `run_id: u64`,
`ask_step: StepIdx`, `answer_slot: SlotIdx`, `boundary_seq: u64`, in order) or
`NoPendingAsk` (tag 16, no fields). The answer selector (`ticket`) is the
observed `ask_step` as a `u64`, or `65_536 + answer_slot`. The answer bytes
contain exactly one Postcard `SlotValue` and are limited to 65,536 bytes.
Omitted taint is `Clean`.

Retain the original run, selector, sequence, and answer together. After an
ambiguous response, resend the same bound request; **do not query for a new
sequence to retry an old answer**. A loop can revisit the same step and slot.
A well-formed answer with a stale selector or sequence returns `BadRequest`
without queueing an answer or changing the journal. `AcceptedRun` acknowledges
queueing, not durable application. It is not an idempotent receipt: a retry
may be rejected after its original occurrence has been answered or closed.
If two requests are queued while the original occurrence is still pending,
only the first to consume it can apply. The other is discarded before any
journal change.

The legacy unbound `AnswerAsk` payload retains tag 5 and still decodes, but
always returns `BadRequest`, even on the first Ask. Existing header IDs and
Postcard tags do not change; upgrade both peers and never fall back to an
unbound answer.

The CLI connects to the socket at the database path with its extension
replaced by `.sock`. Start `ipc-serve` with `--socket` set to that path:

```sh
velvet-ballistics inspect-pending-ask "$run" --db "$db" --emit yaml
velvet-ballistics answer "$run" --slot "$answer_slot" --boundary-seq "$boundary_seq" \
  --value "$answer_file" --db "$db"
```

Use `answer_slot` and `boundary_seq` from the first command and keep them
with the prepared value. The answer command does not inspect or refresh them.

## Listing events

`ListEvents` returns the retained events of a run whose `sequence` is
`from_sequence` or higher. A sequence is given to an event when it is recorded
and never changes while the server runs. The events of one run are in order but
not consecutive, because all runs share one count. To read on, ask from the
last sequence plus one. The history is bounded and drops its oldest events
first; draining the trace does not change it. Counting starts again when the
server restarts.

`AcceptedRun` for `CancelRun`, `AnswerAsk`, `CompleteAction`, `FailAction` and
`SubmitBoundGateDecision` acknowledges queueing. A command that comes too late is
dropped: the run gets an event of kind `Unknown`, and the server prints the run,
the reason and the count to its error output. Read the run to learn the outcome.

## Connections

The server holds 256 connections. A newcomer to a full table takes the place of
the connection idle longest. A request must be complete within 30 seconds of its
first byte, and a reply must be read within 30 seconds; more bytes do not extend
either limit. A connection without a request is closed after 30 seconds.

## Returning an action result

Keep the `vb_core::ActionTicket` that accompanied the action dispatch (recorded
in `ActionScheduledTicket`). Send that ticket unchanged, not one looked up by
step when the work finishes. Retries may share the step, sequence and
idempotency key. The frame correlation ID pairs a response with a request; it
is not a dispatch ticket.
`ListEvents` reports scheduled steps, not worker tickets; it is not a way to
obtain authority. Both `output` and `error` are limited to 65,536 bytes.

| v1 frame command (flags = 0) | Postcard `IpcPayload` variant | Body, in order |
| --- | --- | --- |
| `CompleteAction` (7) | `CompleteActionTicket` (tag 12) | `ticket: ActionTicket`, `output: Vec<u8>` containing Postcard `IpcActionOutputPayload` |
| `FailAction` (8) | `FailActionTicket` (tag 13) | `ticket: ActionTicket`, `error: Vec<u8>` (reported as `Unknown`, nonretryable) |

The ticket encodes `run`, `step`, `seq`, `action`, `run_attempt`, `attempt`,
`idempotency_key`, `capacity`, `fencing_token`, in that order. The server uses
`ticket.run` and checks every field, including the fence, against the pending
dispatch. A recovered dispatch accepts its original ticket; a superseded or
consumed ticket receives `BadRequest`. `AcceptedRun` acknowledges queueing,
not durable completion. The shard checks ownership again before recording the
result.

**Compatibility:** Header IDs and all existing Postcard tags are unchanged.
Legacy `CompleteAction` (payload tag 6) and `FailAction` (tag 7) with
`run_id` and a `u64` step still decode, but always receive `BadRequest`, even
on the first attempt. The server never reinterprets this `u64` as a fencing
token: old step numbers and fence values can overlap. Old servers do not
understand the new payload variants.
Upgrade both peers; never retry with a step-only payload.

The direct Rust method `Runtime::complete_action(run, step)` also refuses
step-only delivery before enqueue. Use `complete_action_with_output(ticket, output)`
instead. The low-level `ShardCommand::ActionCompletedLegacy` is kept
for source compatibility but cannot advance a run.

## Forbidden

```text
HTTP ingress
JSON routing
unbounded channels
blocking producer admission
```

Unix domain sockets provide local process integration through `IpcServer` and the CLI IPC server. Shared-memory rings remain a future transport using the same bounded binary frame contract.
