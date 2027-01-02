# Runs corpus format

`runs.json` is a JSON array of cases. It is derived only from the permitted sections of `docs/flowlang/spec.md`. The build guide requires the program, contract, input, ordered request outcomes, and expected states, requests, and result, but does not prescribe their JSON field names. This file defines those names for this directory. A case whose expected behavior the spec does not decide is omitted and recorded in `UNDECIDED.md`.

## Case

```json
{
  "name": "unique_case_name",
  "spec": "Execution",
  "program": "complete canonical Flowlang source",
  "contract": {},
  "input": {},
  "start_ms": 0,
  "events": [],
  "requests": [],
  "expect": {
    "states": [],
    "requests": [],
    "result": {}
  }
}
```

* `name` is unique and stable. `spec` is the deciding heading.
* `program` is complete source text, not a file reference. The named programs `divide`, `refund`, and `nightly` are local minimal fixtures, not quotations from the spec.
* `contract` is the semantic host contract needed by the case. It uses explicit JSON rather than another corpus's draft file format. Keys used here are `runtime`, `limits`, `actions`, `targets`, `flows`, `roles`, `events`, `reporters`, `readers`, and `writers`. Omitted entries mean no such grant exists.
* `input` is the root graph's JSON input. `start_ms` is its accepted start in integer milliseconds. Times are relative to that start.
* `events` are external occurrences in arrival order. `requests` are the scripted outcomes of operation requests in request order. Both are consumed only when the runtime reaches that point.

## Requests and external events

A request script entry identifies the expected effect and supplies one outcome:

```json
{"effect":"task","state":"charge","attempt":1,"outcome":{"kind":"ok","value":{}}}
```

`effect` is `task`, `http`, `call`, `reader`, `writer`, `ask`, `event`, `report`, `heartbeat`, `settle`, `cancel`, or `redrive`. `state` is the source state name. `attempt` is one-based. `outcome.kind` is one of:

* `ok`: `value` is the successful result.
* `error`: `code` and optional `cause`, `origin`, and HTTP `status` describe an ordinary error.
* `timeout`, `hb_timeout`, or `socket`: the corresponding unresolved attempt ending.
* `crash`: no outcome is recorded; processing resumes only when a later `resume` event occurs.
* `pending`: no final response yet.

`request_key` may explicitly state the operation key. Otherwise the expectation is the key defined by Effects, including unchanged arguments and key across retries and redrives. `bytes` may state frozen argument bytes. A request entry is both stimulus and oracle: an unexpected request is a failure.

An event is one of the following objects:

```json
{"kind":"advance","ms":1000}
{"kind":"clock","ms":-100}
{"kind":"cancel"}
{"kind":"revoke"}
{"kind":"crash"}
{"kind":"resume"}
{"kind":"reply","effect":"task","state":"charge","attempt":1,"duplicate":true,"outcome":{"kind":"ok","value":{}}}
{"kind":"answer","state":"approve","value":true,"authenticated":true,"role":true,"grant":true,"at_ms":10}
{"kind":"external_event","state":"deployed","key":"abc","value":{},"at_ms":10}
{"kind":"settle","state":"charge","answer":"Final","outcome":{"kind":"ok","value":{}}}
{"kind":"redrive"}
{"kind":"fault","code":"Diverged"}
```

`advance` moves the observation clock forward. `clock` supplies a raw clock reading, possibly backwards; the recorded run time must never decrease. `cancel`, `revoke`, `crash`, `resume`, `redrive`, and `fault` inject their named control action. A `reply` may be late, repeated, foreign, or reordered; `duplicate:true` means the same ticket or response is delivered again and must change nothing. `answer` and `external_event` carry the listed admission facts. `settle` answers an unresolved mutation with `Final`, `NoEffect`, `Pending`, or `Unknown`; `Final` carries an `outcome`.

## Expected result

`expect.states` is the ordered list of committed state entries. Each entry has `path`, `state`, `kind`, and `ending`. `ending` is `entered`, `ok`, `error`, `failed`, `succeeded`, `cancelled`, `faulted`, or `suspended` as applicable. Composite entries use paths containing branch, unit, or round numbers.

`expect.requests` is the exact ordered list of effect requests, using the same identifying fields as request scripts plus `key` and `args` where the spec determines them. It includes retries and excludes refused duplicate replies. `expect.result` is one of:

```json
{"status":"running"}
{"status":"succeeded","value":{}}
{"status":"failed","code":"Example","cause":"public text","origin":"Example"}
{"status":"cancelled","code":"Cancelled"}
{"status":"faulted","code":"RunTimeout"}
{"refuse":"E_INPUT"}
```

`origin` is omitted when it equals `code`. `value`, `code`, and `cause` are JSON representations of the corresponding Flowlang values. A refusal means the run or redrive is not accepted and has no expected states or requests. Optional `history` assertions name required records such as `intent`, `outcome`, `timer`, `handler`, `unresolved`, and `terminal`; they never replace the three required expectations.

## Coverage and validation

There is at least one successful run per state kind and separate runs for each ending decided by the spec. Named scenarios cover success, every listed ordinary failure, and timeout where applicable. Composite cases include child cancellation and propagation. Durability cases cover crashes on both sides of intent and outcome, duplicate replies, `Uncertain`, resume, and redrive. Phase 7 cases cover `E_INPUT`, `E_APPROVAL`, `E_REVOKED`, `E_CAPACITY`, and `E_REDRIVE`.

Validate every JSON file with `jq empty`. Do not infer expected behavior from an implementation. The spec does not define concrete host-contract JSON, canonical encoding bytes for every fixture, wall-clock timestamps, or implementation-specific history serialization, so those are represented semantically and any remaining ambiguity is listed in `UNDECIDED.md`.
