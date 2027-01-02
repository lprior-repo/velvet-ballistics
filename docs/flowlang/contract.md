# Flowlang 1.6 host contract JSON

This is the implementation format for `contract::parse`. The specification is authoritative.
A contract is a UTF-8 JSON object. Every object in this format is closed: unknown, missing,
and repeated keys are refused with `E_CONTRACT`. Keys are not case-insensitive. JSON null is
not a substitute for an omitted optional field. Numbers must be JSON integers in `u64` range,
never fractions, exponents, negative values, or strings.

Locations in diagnostics are one-based byte line and column numbers. JSON paths use the form
`limits.source_bytes` and `grants[0].args_type`. Parsed Flow types, conditions and patterns
retain their original text and location in `Text<T>`. `contract::parse` does not retain AST
nodes owned by the syntax lane; its syntax boundary is `syntax_text`.

## Top-level object

| Key | Required | Meaning |
| --- | --- | --- |
| `identity` | yes | object with `tenant`, `deployment`, and nonempty `checker_identities` array of strings |
| `runtime` | yes | `"dag"` or `"workflow"` |
| `conditions` | yes | object described below |
| `names` | yes | object with `units` array of strings and `assertion_density` nonnegative integer |
| `types` | yes | object with `declarations` array and `root` object |
| `trigger` | yes | trigger object described below |
| `grants` | yes | array of grant objects |
| `flows` | yes | array of flow objects |
| `people` | yes | object with `roles` and `events` arrays |
| `permissions` | yes | object with `observe`, `exhausted_return`, and `repeat` arrays of state strings |
| `error_codes` | yes | array of public failure codes |
| `limits` | yes | object containing every limit below |
| `redrive` | yes | redrive object |

Arrays represent sets where uniqueness is specified. Input order is retained, while semantic
lookups use sorted names. No clock, environment, locale, or random input affects parsing.

## Conditions, names, types, and trigger

`conditions` has optional `requires`, `ensures`, `permit_narrowing` (default false), and
`kept_assertions` (default empty). `requires` and `ensures` are arrays of condition objects
with required `text` and optional `kind`, currently only `assert` for retained program
assertions. Each kept assertion additionally requires `graph`, `state`, `kind` (`requires`,
`ensures`, `assert`, `never`, or `expect`), and `text`. Conditions are Flow expressions; the
checker applies the scope of `in`/`out` or `args`/`res` when consuming them.

`names.units` contains additional unit words and `names.assertion_density` is the multiplier
above the specification minimum. Zero requests only the specification minimum.

`types.declarations` is an array of objects with `name` (without `#`), `visibility`
(`public`, `sensitive`, or `secret`), and `type` (Flow type text). Names and aliases must be
unique. `types.root` contains required `input` and `result` objects, each with `name` and
`graph`; names must refer to declarations. Root graph names must be valid Flow names.

`trigger` is one of:

```json
{"kind":"manual"}
{"kind":"webhook"}
{"kind":"event","event_type":"shop.refund_requested","input_type":"refund"}
{"kind":"schedule","cron":"30 2 * * *","input_type":"job"}
```

Event types are 1–256 bytes. Event and schedule triggers require an input type declared in
`types`. Schedule fields follow the specification's five-field cron grammar; impossible or
malformed schedules are refused.

## Limits

Every key is required. Values are unsigned integers in bytes, milliseconds, records, or count
as named. Zero disables the resource; this does not waive a limit that the language itself
requires to be positive.

| Key | Unit |
| --- | --- |
| `source_bytes` | bytes |
| `checker_fuel` | checker steps |
| `solver_resource` | solver resource units |
| `work_units` | units per run |
| `max_bytes` | logical output bytes |
| `memory` | bytes |
| `concurrent_lanes` | lanes |
| `operations_in_progress` | operations |
| `history_records` | records |
| `history_bytes` | bytes |
| `kept_events` | events |
| `retention_sensitive_data` | milliseconds |
| `physical_sends` | sends |
| `adapter_operations` | adapter operations including lookups |
| `child_runs` | child runs |
| `bytes_of_output` | bytes |
| `run_deadline` | milliseconds |
| `loop_rounds` | rounds |
| `restarts` | restarts |
| `cleanup_work` | work units |
| `cleanup_time` | milliseconds |
| `accepted_events` | events |
| `longest_service_requested_delay` | milliseconds |

The first thirteen names correspond directly to the specification table. The remaining ten
make the right-hand column explicit instead of relying on ambiguous duplicate labels.

## Grants

Each grant is a complete operation policy. It never combines fields with another grant.
`states` is a nonempty array of `graph.state` strings, or the single string `"*"` meaning any
state. Every grant has:

| Key | Required | Meaning |
| --- | --- | --- |
| `alias` | yes | operation alias |
| `kind` | yes | `task`, `http`, `call`, `reader`, `writer`, `ask`, `event`, or `report` |
| `states` | yes | state list or `"*"` |
| `modes` | yes for task/call/map-like operations | array of `req`, `sync`, `token`, `worker`, `wait`, `start`, or `lane` as applicable |
| `capabilities` | yes | array of capability strings |
| `args_type` | operation-dependent | Flow type text for arguments or source data |
| `result_type` | operation-dependent | Flow type text for results, or `null` for no result |
| `errors` | yes | array of declared ordinary error codes |
| `credential` | HTTP only | credential alias string or null |
| `origin` | HTTP only | fixed HTTPS origin string |
| `methods` | HTTP only | nonempty array of HTTP methods |
| `path_type` | HTTP only | Flow type text |
| `to` | effects with deadlines | maximum attempt/wait milliseconds |
| `hb` | task only | maximum heartbeat interval milliseconds, or null for none |
| `conc` | map-like operations | maximum concurrent lanes |
| `mutates` | yes | boolean |
| `uncertain` | yes | boolean permission for `Uncertain` |
| `deduplicates` | mutating operations | boolean; must be true when logical retry is allowed |
| `statuses` | HTTP only | array of `{status,body_type}` objects outside 200–299 |
| `headers` | HTTP only | array of `{name,field}` response-header mappings |
| `undeclared` | data-returning operations | `drop` or `refuse` |
| `requires` | optional | condition over `args` that must be proved |
| `ensures` | optional | condition over `args` and `res` tested at runtime |
| `accepts_sensitive` | optional | boolean, default false |

Task modes are `req`, `sync`, `token`, and `worker`; call modes are `wait` and `start`.
Readers and writers use the source/sink operation role, and may have `conc`, `to`, argument
and result types as appropriate. Ask grants use a role alias, report grants use a reporter
alias, and event grants use an event alias. `kind` determines which optional operation fields
are legal; irrelevant fields are unknown parts and are refused.

A mutating operation without deduplication may permit retries only where the specification
allows them. `deduplicates:false` does not itself authorize a retry. `uncertain:true` never
means that an uncertain mutation may be retried.

## Flows, people, and events

Each flow entry has `alias`, `deployment`, and nonempty `modes` (`wait` and/or `start`).
Aliases are unique. Cross-deployment call graphs must be acyclic and wait chains at most 16.

`people.roles` entries have `alias`, nonempty `who` array of authenticated person identifiers
or role expressions, `answer_type`, `question_type`, `accepts_sensitive` boolean, and
`undeclared` (`drop` or `refuse`). `people.events` entries have `alias`, `source`, `payload_type`,
`keeping_time` milliseconds, `greatest_count`, and `undeclared`. Aliases are unique within
their collections.

## Permissions and public errors

`permissions.observe` contains state strings permitted to observe `time`, `uuid`, or `random`;
use objects `{state,kind}` to avoid granting all three implicitly. `exhausted_return` contains
loop states permitted to use `exhausted=return`. `repeat` contains composite states permitted
to repeat effects. Every entry must be a valid state string or `"*"` only where the operation
format explicitly permits any state.

`error_codes` is an array of ordinary error codes that `fail` states may declare publicly.
Names must match Flow `error_code`; built-in names, hard faults, duplicates, and HTTP status
ranges outside 100–599 are refused.

## Redrive

`redrive` has required `who` (nonempty array of authenticated role/person identifiers),
`within_seconds`, and `times`. Zero `times` disables redrive. A successor must retain program,
contract and input identity, settle unresolved mutations before re-entry, and obey the
specification's failed/cancelled/faulted path rules. DAG runtime contracts must set `times` to
zero because DAG has no redrive.

## Digest and validation boundary

`Contract.digest` is lowercase hexadecimal SHA-256 of the exact input bytes, including JSON
whitespace and final newline. It is computed before parsing and is not a digest of a
normalised value. Syntax text is passed once per field through `syntax::parse_type` or
`syntax::parse_expr`; syntax findings are converted to `E_CONTRACT` at that field's JSON
location. Cross-checks verify type visibility values, root declarations, alias uniqueness,
and trigger syntax. Matching a grant to a program and proving its conditions belong to the
later authority and verification phases.
