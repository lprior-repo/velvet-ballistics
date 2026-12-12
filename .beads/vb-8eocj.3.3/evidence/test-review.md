# Test Review — vb-8eocj.3.3

Suite: `crates/workspace_tests/tests/vb_f1_repeat_counter_ownership.rs`
(20 tests after this branch adds `repeat_two_owners_share_counter_slot`).

## Coverage against plan requirements

| REQ | Tests |
| --- | --- |
| REQ-1 foreign writer (explicit output + kind-specific surfaces) | `repeat_body_output_mutated_to_counter`, `test_implicit_counter_writers` (ForEachStart, ForEachNext, TogetherBranch, CollectNext, ReduceStart input/accumulator, ReduceNext), `test_collect_start_foreign_write`, `test_together_join_foreign_write`, `repeat_body_kind_retry_check`, `repeat_body_kind_error_handler`, `repeat_counter_ask_resume_foreign_write` |
| REQ-2 owner error-routes to own counter | `repeat_owner_error_slot_mutated_to_counter` |
| REQ-3 paired check error-routes to counter | `repeat_check_error_slot_mutated_to_counter` |
| REQ-4 duplicate owners on one slot | `repeat_two_owners_share_counter_slot` (new) |
| REQ-5 valid canonical Repeat passes and executes | `repeat_max1_executes_once`, `repeat_max3_executes_three_times` |
| Guard against over-rejection | `test_explicit_reservation_before_owner`, `test_explicit_reservation_after_owner`, `malformed_ir_loop_rearm_region_crossing_edge`, `test_jump_forward_target_ok`, `test_jump_self_backward_edge`, `repeat_check_next_none`, `repeat_check_next_done` |

## Assertion strength

- Negative probes assert the full error triple via
  `expect_repeat_counter_foreign_write(result, owner, writer, slot)` — not
  `is_err()`-only — so a validator that rejects with the wrong writer or
  slot fails the suite.
- Positive execution tests assert `Finished` status and exact counter write
  values at the runtime slot, pinning the monotonic attempt sequence.
- `repeat_two_owners_share_counter_slot` pins owner = original RepeatStart,
  writer = mutated trailing node, slot = shared counter slot.

## Determinism and API surface

- All probes go through the public `CompiledWorkflow::try_from_parts` on
  `to_parts()` bundles; no internals reached.
- No randomness, no clocks, no `#[ignore]`, no commented-out tests.

## Mutation resistance

Each `writes_slot` arm and each ownership branch (duplicate owner, owner
error slot, paired-check error slot) has at least one probe that flips it,
so mutating the validator to skip a check turns a named test red.

## Verdict

**Approved.** 20/20 pass on this branch
(`cargo test --test vb_f1_repeat_counter_ownership`, see evidence below).