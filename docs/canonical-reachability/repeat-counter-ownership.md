# Canonical Source Reachability: Repeat Counter Ownership

Bead `vb-8eocj.3.3` — Reject foreign writes to owning Repeat counters.

This document proves the negative-reachability claim from the bead: every
malformed shape that `repeat_counter_ownership::validate` rejects is reachable
only by manually mutating the IR (`to_parts()` → `try_from_parts`), never from
canonical source lowering.

## Construction and entry points

- Canonical lowering: `lower_canonical_repeat`
  (`crates/vb_compile/src/mod_compile_lowering/canonical_repeat.rs`) is the
  sole producer of `RepeatStart`, `RepeatCheck`, and `RepeatFinish` nodes from
  source. One source `repeat` construct emits exactly one lowering.
- Validation entry: `CompiledWorkflow::try_from_parts` runs
  `repeat_counter_ownership::validate`
  (`crates/vb_core/src/workflow/repeat_counter_ownership.rs`) on every parts
  bundle, including the canonical builder's output.
- Slot allocation: `SlotCompiler::allocate_slot`
  (`crates/vb_compile/src/mod_compile_lowering/part_08.rs:43-52`) returns
  `slot_count()` and then grows the reservation monotonically
  (`reserve_slots` never shrinks).

## Invariants

**I1 — Slot freshness.** Every slot produced by canonical lowering comes from
`allocate_slot`, which hands out the index strictly above every previously
allocated or reserved slot. Distinct `allocate_slot` calls within one compile
therefore return distinct slots.

**I2 — Single owner per counter slot.** Each source `repeat` construct calls
`lower_canonical_repeat` exactly once, emitting exactly one `RepeatStart`
with `output = attempt_slot` (`canonical_repeat.rs:31-42`). With I1, no two
`RepeatStart`s in canonical IR share an output slot, so the duplicate-owner
branch in `identify_counter_owners`
(`repeat_counter_ownership.rs:26-29`) never fires from canonical source.

**I3 — No error-slot writes.** Every node in the canonical repeat region —
`RepeatStart`, the body-result `Copy`/`SetConst`
(`emit_body_result`, `canonical_branch_body.rs:173-190`), `RepeatCheck`, and
`RepeatFinish` — is assembled via the `node` constructor
(`node_assembly.rs:29-45`), which sets `ErrorRouting::None`. An absent error
slot can never equal the counter slot, so the owner and paired-check
error-slot branches (`repeat_counter_ownership.rs:49-53, 60-64`) never fire.

**I4 — No foreign writers.** Body outputs (`emit_scoped_typed_body`) and the
result slot are I1-fresh and differ from `attempt_slot`. Kind-specific write
surfaces checked by `writes_slot` (ForEach item/iterator slots, Together
accumulators, Collect source/collector, Reduce input/accumulator, RetryCheck
policy slot, ErrorHandler error slot, AskResume answer) are likewise
I1-fresh slots distinct from `attempt_slot`. The only node besides the owner
that references the counter slot is the paired `RepeatCheck`
(`push_repeat_continuations`, `canonical_repeat.rs:96-113`), which satisfies
`is_paired_check` (`repeat_counter_ownership.rs:77-113`) by construction:

- `attempt_slot` equals the owner's output slot;
- `check.done == start.done` (both `layout.done`);
- canonical layout places check strictly between body and done
  (`RepeatLayout::new`, `canonical_repeat.rs:66-79`: `body < check < done`);
- `check.routing.next.step() == Some(start.body)` (`next = Some(layout.body)`).

So `is_paired_check` holds and the paired check is exempt.

## Conclusion

Canonical IR never triggers `RepeatCounterForeignWrite`. Every rejected shape
covered by the suite is a malformed-IR mutation:

| Requirement | Rejected shape | Test (malformed IR) |
| --- | --- | --- |
| REQ-1 foreign explicit output | body output mutated to counter | `repeat_body_output_mutated_to_counter` |
| REQ-1 foreign kind-specific writer | ForEach, CollectStart, TogetherJoin, Reduce, RetryCheck, ErrorHandler, AskResume writers | `test_implicit_counter_writers`, `test_collect_start_foreign_write`, `test_together_join_foreign_write`, `repeat_body_kind_retry_check`, `repeat_body_kind_error_handler`, `repeat_counter_ask_resume_foreign_write` |
| REQ-2 owner error-routes to own counter | owner error slot mutated to counter | `repeat_owner_error_slot_mutated_to_counter` |
| REQ-3 paired check error-routes to counter | check error slot aliased to counter | `repeat_check_error_slot_mutated_to_counter` |
| REQ-4 two owners share counter slot | second `RepeatStart` reuses counter slot | `repeat_two_owners_share_counter_slot` |
| REQ-5 valid canonical Repeat passes | unmutated compile + execution | `repeat_max1_executes_once`, `repeat_max3_executes_three_times`, reservation and edge cases |

All probes mutate `workflow.to_parts()` and re-enter through
`CompiledWorkflow::try_from_parts`; none is produced by canonical lowering.