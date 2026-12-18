---
section: 21
title: "Binary IPC Protocol"
parent: velvet-ballistics-MASTER.md
---

## 21. Binary IPC Protocol


Fastest ingress is direct in-process Rust API. External local process ingress uses binary IPC.

The production frame begins with a fixed 24-byte header. Every multi-byte field
in this IPC header is little-endian. This is not the 60-byte storage record
envelope and does not contain storage-envelope BLAKE3 or CRC32C fields.

Frame wire format:

```text
magic:       u32 = 0x56424C54  # VBLT
version:     u16
command:     u16
flags:       u16
reserved:    u16
correlation: u64
payload_len: u32
payload:     postcard-encoded bytes
```

Required IPC commands:

```text
SubmitRun
SubmitRunInline
CancelRun
InspectRun
ListEvents
AnswerAsk
CompleteAction
FailAction
DrainTrace
Health
Shutdown
```

The commands listed above retain wire IDs `1..=11` in that order. IPC v1 also
assigns `18` to `SubmitBoundGateDecision` and `19` to `InspectPendingAsk`.
Every other `u16` command value is reserved and must decode as a
typed `UnknownCommand(value)`/equivalent and be rejected by dispatch. This
reserved range explicitly includes the former semantic query/verification IDs
`12..=16` (`ListRuns`, `GetMetrics`, `GetWorkflowGraph`, `GetTaintReport`, and
`VerifyWorkflow`); they are not supported IPC v1 commands unless a future master
contract revision assigns them explicit wire IDs and acceptance evidence.

For `AnswerAsk`, [inspect and retain the original Ask boundary](../binary-ipc.md#answering-an-ask).
The unbound payload decodes but is never authorized.

For `CompleteAction` and `FailAction`, send the producer's full dispatch ticket
using the [action-result payloads](../binary-ipc.md#returning-an-action-result).
The legacy step-only payloads decode but are never authorized.

Forbidden on IPC:

```text
HTTP ingress
JSON routing
unbounded channels
blocking producer admission
text command protocol
runtime YAML submission without prior compile/validation
```

IPC decoder requirements:

1. Validate magic before allocation.
2. Validate payload length against configured maximum before reading payload.
3. Decode Postcard into typed payloads only.
4. Return typed IPC errors for malformed frames.
5. Fuzz arbitrary bytes.

---
