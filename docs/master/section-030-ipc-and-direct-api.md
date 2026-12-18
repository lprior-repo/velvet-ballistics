---
section: 30
title: "IPC and Direct API"
parent: velvet-ballistics-MASTER.md
---

## 30. IPC and Direct API

Fastest ingress is direct Rust API. External local ingress uses binary IPC.

Command registry is generated from `contracts/ipc_commands.ron`.

Required commands:

```text
InstallArtifact
SubmitRun
CancelRun
InspectRun
ListEvents
InspectPendingAsk
AnswerAsk
CompleteAction
FailAction
ReplayRun
IncidentReport
DrainTrace
Health
Shutdown
```

Ask callers retain the ticket from `Runtime::current_pending_ask_ticket`
(or the run, step or slot selector, and sequence reported by
[`InspectPendingAsk`](../binary-ipc.md#answering-an-ask) over IPC). An answer
retry uses the original boundary rather than looking up the current one.

Worker results use the ticket captured at dispatch: call
`Runtime::complete_action_with_output(ticket, output)` or
`Runtime::fail_action(ticket, failure)`. The old `complete_action(run, step)`
method cannot identify a dispatch and does not enqueue a completion. The
[IPC result commands](../binary-ipc.md#returning-an-action-result) enforce the
same distinction.

Forbidden in IPC runtime core:

```text
HTTP
JSON routing
text command protocol
runtime SDK source submission
runtime YAML submission
unbounded payloads
unbounded response pages
blocking producer admission
```

---

