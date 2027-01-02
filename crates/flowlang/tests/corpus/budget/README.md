# Budget corpus: spec undecided points

Case count: 0.

The build guide requires omitting a case when the spec does not decide it. The permitted sections alone do not supply enough definitions to construct complete, canonical programs and contracts or to hand-compute their resource totals. No Rust code was read or run.

## Undecided points

- The permitted sections do not define the syntax of complete states, graphs, triggers, assertions, or host contracts, so complete canonical programs and their contract values cannot be derived from this section set alone.
- `Cost` does not give `W(v)`, the length of the canonical encoding. It refers to another section for that definition. Consequently operand-and-result sums `L`, built-in costs, and work totals cannot be reduced to integers.
- `Cost` refers to built-in tables for surcharges, but those tables are outside the permitted sections. Operator, call, fold, and macro charges therefore cannot be completed number by number.
- `Budgets` gives aggregation rules but no base additive charge for a state, pass, choice guard, effect, parallel join, map read/selection/process/write, reduce or loop round, call, retry, handler, or final record.
- The size of the reserved cleanup, cancellation, and final-record budget is not specified. Exact E_WORK boundary totals therefore cannot be computed.
- Engine memory and history bytes per construct are implementation-defined. Those limits are omitted as instructed, but the spec also does not say how their implementation-dependent values interact with a fixed numeric E_WORK expectation.
- For effects, the permitted sections do not give numeric values or formulas for attempt base cost, `max_sends`, longest waits, jitter, service-requested delay, heartbeats, lookups, or settlement time.
- For parallel branches, the join charge and per-branch charges are not given. For maps, the unit/result-retention charges and the exact treatment of partially filled positions at `conc` are not numerically defined.
- For reduce and loop, the per-round charge is not given. For repeats, the whole-operation charge and retry/handler additions are not given.
- `Limits` names resources but gives no contract field names, units, or numeric ceilings for work, sends, adapter operations, child runs, output bytes, memory, concurrent lanes, operations in progress, history records/bytes, events, retention, cleanup, loop rounds, restarts, or delays.
- `Deadlines` defines ordering and nesting but no numeric ceilings for `to`, `hb`, attempt timeouts, waits, service-requested delays, or other time limits. Thus an at-ceiling/one-past pair cannot be selected from these sections alone.
- `Logical size` gives formulas, but without the permitted type, state, and contract syntax there is no decidable complete value/list/window boundary program. It also does not define how engine overhead is separated from logical value bytes for E_LIMIT.
- The permitted sections do not define the diagnostic `at` and `line` placement for each E_WORK, E_TIMEOUT, and E_LIMIT boundary, so those fields cannot be assigned reliably.

## Verification

`cases.json` is an empty JSON array. There are no sums to recompute; Python verification checks that zero cases contain zero numeric sums.
