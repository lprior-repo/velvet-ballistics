# Four decisions of Lewis, ready to build

Decided on 28 December 2026. No code is written yet. Two agents can take one part each, on branches `feat/language` (1 and 2) and `feat/queries-and-retry` (3 and 4).

Rules for both: a failing test first, through the real compiler, command or server. No stored format changes. A new state change is a TLA+ action that is replayed on the real code; a new decision is a small `const fn` with a Verus contract, pinned callers and planted bugs.

## 1. `finish: {result: 0}` returns the number 0

A bare integer that an author writes where a value is expected is a number, never a slot, in every field of a source file: `finish`, and the inputs of all steps. A quoted integer is not a slot either. Slot numbers stay possible only in hand-built plans. Work item VB-103; places: `vb_compile/src/mod_compile_lowering/canonical_finish.rs`, `finish_inputs.rs`, `part_05_utility.rs`, `numeric_source_inputs.rs`.

## 2. `reduce` names its list item with `each`

```yaml
reduce: {variable: total, input: prices, each: price, initial: 0, steps: [...]}
```

- `variable` names the running value, as today. `each` names the current list item, as `variable` does in `for_each`.
- `each` is optional. A `reduce` without it compiles exactly as before, with the same digest.
- The name is known only in the body, also in nested steps, `choose`, `do` and handlers. It is refused when it equals `variable` or a reserved name.
- The item keeps its secrecy mark.
- The start and the later writes of the running value use one slot; today they use two.
- If the engine cannot give the body the item without a new field in the stored plan, stop and ask Lewis.
- Tests: a sum over distinct numbers, empty list, one element, nested `reduce`, secret element, restart in the middle of the body. Property test: `reduce` with `+` equals `sum`.

Work item VB-102; place: `canonical_reduce.rs`, `canonical_reduce/body.rs`.

## 3. Three questions a client can ask the server

| Question | Answer | Work item |
|---|---|---|
| `ListSetAside { from_run, limit }` | the stored runs that the server did not take up, each with its reason, and how many wait | VB-017 |
| `CommandOutcome { run_id, ticket }` | `Applied`, `Dropped { reason }`, `Queued` or `Unknown`, from a bounded table | VB-044 |
| lost events, next to `ListEvents` | how many events were dropped | VB-045 |

New commands and answers go at the end with tags of their own. A client of today works unchanged against the new server, and a new client gets a clear refusal from an older one: prove both with golden bytes. The command line shows each answer.

## 4. A failed run can be redriven or started over, like Step Functions

- **Redrive: `retry <run>`.** The same run goes on from the step that failed. Finished steps are kept and do not run again. The failed step starts at attempt 1 with all its attempts; today it goes on at the attempt it had reached. The same inside a loop, a group and a handler. The redriven call has a new key, a late answer from before does not count, and an approval from before does not either (PO-VERUS-148).
- **Start over: `retry <run> --from-start`.** A new run with a new number and the same workflow, inputs, policy, rights and durability. The old run stays as it is. A secret input is not stored, so the command asks for it again.
- `retry` works for journaled runs too (VB-101). When a run cannot be redriven (live, finished, cancelled, history full), the command says why and names `--from-start`.
- Models: `RecoveryCuts` and `AttemptTracking` follow the new rule, with a crash behind every row. A run that an older build redrove at the higher attempt stays readable.
