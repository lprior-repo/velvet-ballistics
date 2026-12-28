# Removed and changed tests on branch fix/U: the author's reasons

Written by the author of the changes. It is **not** an independent review, so no ledger row points at it.
The independent review is `rv4-test-integrity-findings.tsv`: the reviewer RV4 judged every finding on d69c066e7 from the diff.
The ledger rows with RV4 in the last column point at that file. They name file contents, so a file that changed
after the review has no row. A reviewer who agrees with such a finding prints its row with

    bash scripts/check-test-integrity.sh --propose REVIEW BEAD

## Files no build compiled

Cargo never built these files, so no check that ran has been lost. `check-orphan-sources` finds such files now.

| File | Tests | Where the behaviour is checked |
|---|---|---|
| vb_expr `expr_eval/tests/{and_or_short_circuit_tests,inline_tests,integration,mod}.rs` | 195 | each repeats a compiled test of the evaluator |
| vb_expr `expr_eval/tests/integration_store.rs` | 62 kept | became `expr_eval/edge_tests.rs`, compiled and passing; its table-driven tests hold fewer assertion sites |
| vb_expr `expr_eval/proptest_strategies.rs` | 5 | tested only its own unused generators |
| vb_compile `canonical_repeat_edge_tests.rs`, `canonical_repeat_lexical_tests.rs` | 3 moved | `check_repeats` now checks start, check, finish, routes and counter of every repeat; the three lexical tests on counters, routes and the attempt limit moved to the edge file |
| vb_compile `taint/tests/secret_finish_tests.rs` | 21 | tests of the removed `save` step; finish cases are in `type_taint/tests.rs` and `vb_f1_secret_references` |
| vb_core `engine/tests/integration_signals_behavior.rs`, vb_ipc `server/handlers_tests.rs` | 0 | empty files |
| vb_runtime `primitives/for_each/tests.rs` | 19 | the same test names are compiled elsewhere in vb_runtime |
| vb_runtime `tests/proptest/ps_001` to `ps_010` | 31 | timer wheel tests, `timer_wheel_dst`, shard helper tests, new `tests/timer_authority_properties.rs` |
| workspace_tests `ipc_magic_gate.rs` | 14 | used an API that is gone; vb_ipc `reactor_tests` and the frame tests |
| workspace_tests `src/boundary_inventory/*` | 0 | byte-identical copies of compiled files |
| workspace_tests `cancel_kill_lattice_kill_tests.pending` | 18 | `cancel_kill_lattice_tests.rs`, with the 2 missing cases added |
| workspace_tests `runtime_strict_resume_crash_prefix/{checks,fixture}.rs` | 0 | helpers of the replaced version; its 5 corruption tests are compiled now |
| workspace_tests `vb_f1_scalar_do_support/{do_action,negative,positive}` | 20 | the same cases as `vb_f1_canonical_scalar_do` |

## Files switched off with `#![cfg(any())]`

| File | Tests | Reason |
|---|---|---|
| vb_storage `tests/vb_core_atomic_admission_red.rs` | 26 | written against a contract that was never built: 21 fail when enabled. RV4 found that it does not compile at the base and that 14 of the failures came from a stale fixture; with the fixture repaired 19 still fail, on the contract. Admission is checked by `executor/atomic_issuance_tests.rs` and `inputs/atomic_admission_digest_tests.rs` |
| workspace_tests `tests/phase0_scaffold_test.rs` | 77 | checks a repository layout that is gone, and starts a nested cargo |
| velvet_ballistics `agent_context/tests/kani_harnesses.rs` | 0 | Kani harnesses that no Kani run selected |

## Fuzz

| File | Reason |
|---|---|
| `fuzz/stdin_smoke/*` | programs that read standard input once. Each is a target in `fuzz/fuzz_targets/` now, or was deleted because a registered target calls the same body |
| `fuzz/fuzz_targets.rs`, `fuzz/src/bin_common.rs` | only served those programs |
| `fuzz/fuzz_targets/fuzz_retry_postcard_codec_flux.rs` | compared models written in the same file; it called no product code beyond the types |
| `fuzz/src/journal_target/{admission,event,persisted}.rs` | these assertions had never run and were wrong: `accepted_at_seq` and `gate_count` may be 0, node count was compared with its own type's maximum. `RunKilled` is terminal and is listed now. `required_capabilities.len() <= 256` is gone as well: production has no such limit. The tracker checks of `event.rs` ask for every attempt again, 0 included |
| `verification/all-targets.rs` | the example file moved; the test uses a file that exists |

## Changed assertions in tests that run

| File | Change |
|---|---|
| vb_core `tests/proptest_supported_codes.rs` | compares the whole result instead of two parts |
| vb_runtime `engine/tests/tests_blackhat.rs` | `other.is_err()` let any error pass. The test never got past its setup; it demands `AwaitingAction` now |
| vb_runtime `shard/tests/chunk_025.rs` | an exact number of active runs instead of an upper bound |
| vb_runtime `tests/recovery_bdd_tests/part_a.rs` | the one expected result instead of "succeeds or is blocked" |
| vb_runtime `tests/vb_jggy_property_tests.rs` | repeated the production comparison; the table of expected outcomes replaces it |
| velvet_ballistics `tests/durable_retry_cli.rs` | the two exact events of attempt 2 instead of "more than before" |
| velvet_ballistics `tests/f1_secret_callers/{startup,support}.rs` | the old startup test waited for the server to refuse to start and hung: a run with a missing secret is set aside now. The new test checks that state |
| workspace_tests `tests/vb_test_cli_run_lifecycle_behavior.rs` | "printed something" became `require_printed` with the expected text |
| workspace_tests `tests/vb_hxm0_acceptance_catalog.rs` | named a test file that does not exist; a new test checks that the files exist |
| `scripts/audit_spec_citations/{context_tests,ranges}.rs` | expected the hole: a citation counted as right when any path component matched, and `99 - text` was no line |
| `scripts/check_panic_surface.rs` | rewritten; its cases are in `check_panic_surface_cases.rs` |
| `scripts/forbidden_scan/scan.rs` | the script had no caller, named two crates that do not exist and left out four; clippy, panic-surface and unsafe-audit enforce the rules |

## Changes from before this branch, against origin/main 68f2b6d63

I read these and found them intended by the commits 1cb5a26b3, 05f761af8, 1b8eabd5f, 8094c49a3, 24142b705, 2101faa44 and a24ac0deb.

- vb_ipc `server/dispatch_model.rs`: 64 to 66 cases. vb_runtime `shard/lifecycle_tests/resume_model.rs`: 7 to 8 cases.
- vb_storage `journal/startup_discovery_tests.rs`: the row limit counts one more row.
- velvet_ballistics `src/ipc_startup_recovery_tests.rs`: startup sets such runs aside instead of refusing to start.
- workspace_tests `src/bin/dst-verus/replay_tracker.rs`, `tests/shipping_runtime_arena_recovery.rs`: the refused case is supported now.
- workspace_tests `tests/retry_tracker_differential.rs`: only the constructor of the digest changed.

## Changes that other branches brought in with the merge

I did not write these, so for them this is a review.

Diff read; each removed assertion has an exact replacement or its code is gone:

- vb_compile `artifact/retry_generation_tests.rs` (7 tests): deleted by 7f77c6606 together with the module, a copy of retry planning that nothing used.
- vb_ipc `impl_tests/tests_handlers.rs`: a full server lets a new client in and closes the idlest one; the test checks both.
- vb_runtime `lifecycle_tests/chunk_004_c.rs`: a drive without room in the journal queue waits and goes on by itself. Row counts, kinds and sequences are still exact. No test here reaches `QueueFull` in a drive any more.
- vb_runtime `lifetime_owned_origin_validation.rs`, `retry_dst.rs`: a start time in the future counts as no time used. The missing-clock refusal is still exact.
- vb_core `replay/step/primitive_control_tests.rs`: replay follows the failed step to its handler, as the engine does.
- velvet_ballistics `tests/cli/submit_input_boundary.rs`, `submit_retained_inputs.rs`: `--durability none` is refused now (tested in `operator_truth.rs`).
- workspace_tests `shipping_suspension_recovery/fallback.rs`: the exact refusal instead of a part of its text.
- workspace_tests `shipping_nested_gather_budget.rs`, `vb_f1_foreach_negative.rs`: the new limits; the first is refused at the input schema, with its field name.
- workspace_tests `vb_f4_dag_validation/controls.rs`: builds the too deep value as a stored state, because a live store refuses it now. The expected results are the same.
- workspace_tests `vb_vt2f_direct_runtime_api_acceptance.rs`: the trace keeps the end of the older run until the next one pushes it out; both states are exact.


Only the old and new values read, not the whole diff. A reviewer should open these:

- vb_compile `tests/{local_resource_contract,parallel_for_each_profile,vb_xi2f_nested_do_lowering}.rs`
- vb_core `replay/tests/errors_and_build.rs`
- vb_runtime `journal/tests/strict_gate_port.rs`, `runtime/shutdown_failure_tests.rs`, `runtime_tests/commit_boundary_census_extra.rs`, `lifecycle_tests/{chunk_004_a,gate_submission_atomic_failure}.rs`
- velvet_ballistics `workflow_diff/flow_tests.rs`, `tests/lifecycle_integration.rs`, `tests/cli/verify_budget_profiles.rs`
- workspace_tests `dst_ingress.rs`, `vb_f1_source_arena_contract.rs`, `runtime_immediate_retry_atomic_producer/{budgets,low_budget}.rs`
