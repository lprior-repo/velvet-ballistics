# Runs corpus format

`runs.json` is an array of deterministic simulator cases derived from the approved spec and host-contract format. Each case has exactly these fields:

```json
{
  "name":"divide_success",
  "program":"divide.vl",
  "contract":"divide.json",
  "input":{"value":7,"divisor":2},
  "spec":"Choice and Succeed",
  "timeline":[],
  "expect":{
    "states":[{"path":"main","state":"guard","kind":"choice","ending":"ok"}],
    "requests":[],
    "result":{"status":"succeeded","value":3}
  }
}
```

`program` and `contract` name files in this directory. `input` is root JSON input. `spec` names the deciding specification heading or headings. `timeline` is the complete ordered external schedule; there are no implicit events. Each item has an integer `seq`, integer `at_ms` relative to accepted start, and `event`. Every request, reply, timer, clock reading, crash, cancellation, settlement, resume, and redrive is explicit and ordered. Equal `at_ms` values use `seq`, then the spec's same-millisecond priority.

Events are:

* `{"event":"advance"}`: observe `at_ms`.
* `{"event":"observe","kind":"time|uuid|random","value":...}`: supply the recorded observation. `value` is a JSON-encoded Flow value, or `{"error":"TaskFailed"}` when the fact cannot be obtained.
* `{"event":"clock","raw_ms":-1}`: supply a raw clock reading; recorded time never decreases.
* `{"event":"request","operation":"task|http|call|reader|writer|ask|event|report","path":"main.pay","attempt":1,"args":{},"key":"...","outcome":{"kind":"ok","value":{}}}`: dispatch a request and record its scripted outcome. `key` is the hexadecimal canonical encoding from "Operation identity" when the effect has one. `outcome.kind` is `ok`, `error`, `timeout`, `hb_timeout`, `socket`, `pending`, or `none`. `error` has `code` and optional `cause` and `origin`. `none` records intent but no outcome. Requests express JSON arguments, not bytes.
* `{"event":"reply","operation":"task","path":"main.send","attempt":1,"outcome":{"kind":"ok","value":{}},"duplicate":true}`: deliver a late or duplicate reply. A refused reply changes no state.
* `{"event":"answer","path":"main.approve","value":{},"authenticated":true,"role":true,"grant":true,"fits":true}`: deliver a human answer with all admission facts explicit.
* `{"event":"external","path":"main.deployed","key":"abc","value":{},"fits":true,"authenticated":true}`: deliver an external event.
* `{"event":"settle","path":"main.pay","attempt":1,"answer":"Final|NoEffect|Pending|Unknown","outcome":{"kind":"ok","value":{}}}`: answer mutation settlement. `outcome` is required only for `Final`.
* `{"event":"cancel"}`, `{"event":"revoke"}`, `{"event":"crash"}`, `{"event":"resume"}`, `{"event":"redrive"}`, or `{"event":"fault","code":"Diverged"}`: inject that control action.
* `{"event":"phase7","code":"E_INPUT|E_APPROVAL|E_REVOKED|E_CAPACITY|E_REDRIVE"}`: make start, resume, or redrive fail for the stated reason.

`expect.states` lists committed entries in order, each with invocation `path`, source `state`, `kind`, and `ending` (`entered`, `ok`, `error`, `failed`, `succeeded`, `cancelled`, `faulted`, or `suspended`). `expect.requests` is the exact ordered request list, with `operation`, `path`, `attempt`, and JSON `args`; retries appear repeatedly. `expect.result` is `{"status":"running"}`, `{"status":"succeeded","value":...}`, `{"status":"failed","code":...,"cause":...}`, `{"status":"cancelled","code":"Cancelled"}`, `{"status":"faulted","code":...}`, or `{"refuse":"E_..."}`. `origin` is included when different from `code`. A refusal has empty states and requests. Optional `expect.history` lists required record kinds.

A crash before intent is a `crash` followed by `resume` before the corresponding `request`. A crash after intent but before outcome uses a request whose outcome is `none`, then `crash`, `resume`, and settlement or a scripted retry. A crash after outcome places `crash` and `resume` after the request with `ok` or `error`. Duplicate replies are explicit `reply` events and add no expected request. Clock movement uses `clock` and `advance` events. Observations use `observe`; replay after `crash` and `resume` consumes the recorded observation without a new event. Cancellation uses `cancel`.

Cases the approved sources do not decide are omitted individually and listed in `UNDECIDED.md`. Validate all JSON with `jq empty`; never derive an answer from Rust code.
