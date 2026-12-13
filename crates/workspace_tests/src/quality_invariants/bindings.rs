//! Rule map: invariant id → cargo nextest filterset expressions.
//!
//! Each arm of [`filters`] maps one NON-SCAN invariant id from
//! `contracts/invariants.yaml` (the ids from `step_state_valid_transitions`
//! onward, excluding `no_unsafe_in_first_party` and
//! `no_panic_in_first_party`, which are scan-only) to the specific
//! behavioral tests that prove it. Unknown ids return `None`.
//!
//! # Expression format
//!
//! Every expression is a cargo-nextest filterset (`-E`):
//!
//! ```text
//! package(<crate>) & test(<fn_name>)
//! ```
//!
//! - `package()` uses the glob matcher; a bare crate name matches that
//!   package exactly (`vb_core`, `vb_expr`, `vb_ipc`, `vb_storage`,
//!   `vb_runtime`, `vb_compile`, `reference`,
//!   `velvet-ballistics-workspace-tests`).
//! - `test()` uses the contains matcher by default; each function name
//!   below is a unique substring of its test's full path, so the
//!   expression selects exactly the named test (plus any test whose name
//!   extends it, which is still a specific test of the same property).
//! - In-crate unit tests live in the package's lib binary; `tests/*.rs`
//!   files are integration targets of the same package. `package()` +
//!   `test()` selects both without `kind()`.
//!
//! # Provenance
//!
//! Test names and crate ids were verified against the checkout at
//! `6126cff24` by grep, cross-checked against `contracts/tests.yaml`
//! (contract-data sibling, MASTER §36 coverage map). Arms with no
//! dedicated test carry an explicit gap note.

/// Returns the nextest filterset expressions proving invariant `id`.
///
/// Each expression selects at least one specific behavioral test. `None`
/// means the id is unknown to this rule map (scan-only ids and ids outside
/// the §36 invariant list are not mapped).
#[must_use]
pub(super) fn filters(id: &str) -> Option<&'static [&'static str]> {
    let expressions: &'static [&'static str] = match id {
        // ============================================================
        // STATE MACHINE: frame.rs StepState transitions
        // ============================================================
        // Mark-method rejection tests: section36_mandatory_coverage.rs
        // (vb_core integration suite). Transition-validity tests:
        // src/engine/tests/integration_frame_behavior.rs (lib tests).
        "step_state_valid_transitions" => &[
            "package(vb_core) & test(run_frame_mark_running_on_invalid_step_returns_step_state_error)",
            "package(vb_core) & test(run_frame_mark_succeeded_on_invalid_step_returns_step_state_error)",
            "package(vb_core) & test(run_frame_mark_failed_on_invalid_step_returns_step_state_error)",
            "package(vb_core) & test(failed_step_does_not_become_succeeded_without_error_handler)",
            "package(vb_core) & test(state_transition_pending_to_running_to_succeeded)",
            "package(vb_core) & test(state_transition_pending_to_waiting_is_valid)",
            "package(vb_core) & test(state_transition_pending_to_asking_is_valid)",
            "package(vb_core) & test(state_transition_idempotent_same_state_is_valid)",
            "package(vb_core) & test(is_valid_transition_running_to_succeeded_is_true)",
        ],
        // Terminal rejection tests: section36 (tests.yaml) plus the
        // lib-level terminal predicates in integration_frame_behavior.rs.
        "terminal_state_immutable" => &[
            "package(vb_core) & test(terminal_succeeded_state_never_transitions_back_to_running)",
            "package(vb_core) & test(terminal_failed_state_never_transitions_to_succeeded)",
            "package(vb_core) & test(terminal_cancelled_state_never_transitions_to_running)",
            "package(vb_core) & test(state_transition_succeeded_terminal_rejects_running)",
            "package(vb_core) & test(state_transition_cancelled_terminal_rejects_pending)",
            "package(vb_core) & test(is_valid_transition_terminal_rejects_non_same)",
        ],

        // ============================================================
        // TAINT: lattice laws over production value::join_taint
        // ============================================================
        // Production exhaustive-pair tests: src/value/tests.rs (lib).
        // `reference` crate: taint_vs_reference_tests.rs asserts every
        // lattice law against PRODUCTION join_taint over all 5 taint
        // levels (VB-REF-002 differential test).
        "taint_lattice_join_associative" => &[
            "package(vb_core) & test(taint_lattice_join_is_associative)",
            "package(reference) & test(taint_vs_reference_lattice_laws)",
        ],
        "taint_lattice_join_commutative" => &[
            "package(vb_core) & test(taint_lattice_join_is_commutative)",
            "package(reference) & test(taint_vs_reference_lattice_laws)",
        ],
        // GAP: src/value/tests.rs has no dedicated idempotence test
        // (commutativity/associativity/top/bottom do not imply
        // join(a, a) == a). The only test asserting idempotence against
        // production join_taint is the reference differential test; the
        // proof kernel (own rank-based join_taint mirror) is secondary.
        "taint_lattice_join_idempotent" => &[
            "package(reference) & test(taint_vs_reference_lattice_laws)",
            "package(vb_core) & test(test_idempotent)",
        ],
        // join(v, Clean) == v is asserted by the bottom-element test.
        "taint_lattice_join_identity" => &[
            "package(vb_core) & test(taint_lattice_clean_is_bottom_element)",
            "package(reference) & test(taint_vs_reference_lattice_laws)",
        ],
        // join(Clean, Secret) == Secret: top-element test plus the
        // direct join test in engine/tests/integration_workflow.rs;
        // propagation through Finished(SlotValue, Taint) per tests.yaml.
        "secret_never_downgrades" => &[
            "package(vb_core) & test(taint_lattice_secret_is_top_element)",
            "package(vb_core) & test(join_taint_clean_plus_secret_is_secret)",
            "package(vb_core) & test(engine_signal_finished_carries_value_and_taint)",
        ],
        // join(Clean, DerivedFromSecret) == DerivedFromSecret (and the
        // commuted form) in integration_workflow.rs; reference test
        // asserts the derived law against production join_taint.
        "derived_from_secret_never_downgrades" => &[
            "package(vb_core) & test(join_taint_clean_plus_derived_from_secret_is_derived_from_secret)",
            "package(vb_core) & test(join_taint_derived_from_secret_plus_clean_is_derived_from_secret)",
            "package(reference) & test(taint_vs_reference_lattice_laws)",
        ],

        // ============================================================
        // BUDGET: never underflow / never negative / zero transitions
        // ============================================================
        "budget_try_take_never_underflows" => &[
            "package(vb_core) & test(step_budget_exhaustion_returns_false_without_error)",
            "package(vb_core) & test(step_budget_exhausted_returns_false)",
            "package(vb_core) & test(step_budget_try_take_never_panics)",
        ],
        "budget_remaining_non_negative" => &[
            "package(vb_core) & test(step_budget_remaining_reaches_zero_cleanly)",
            "package(vb_core) & test(step_budget_exhaustion_stays_at_zero)",
            "package(vb_core) & test(budget_exhaustion_is_stable_after_zero)",
        ],
        "budget_zero_executes_zero_transitions" => &[
            "package(vb_core) & test(step_budget_zero_never_allows_consumption)",
            "package(vb_core) & test(budget_exhaustion_does_not_advance_pc)",
            "package(vb_core) & test(budget_zero_drive_deterministic_returns_step_budget_exhausted_without_touching_frame)",
        ],

        // ============================================================
        // HANDLE VALIDITY: id valid iff id.as_usize() < arena.len()
        // ============================================================
        // src/value_store/extended_tests.rs (lib): valid handle resolves
        // after insert; empty-store and forged-max handles return typed
        // OutOfBounds errors instead of panicking.
        "handle_validity_checked" => &[
            "package(vb_core) & test(handle_valid_after_insert_symbol)",
            "package(vb_core) & test(handle_valid_after_insert_blob)",
            "package(vb_core) & test(handle_invalid_symbol_on_empty_store_returns_error)",
            "package(vb_core) & test(handle_forged_max_symbol_id_returns_error_not_panic)",
            "package(vb_core) & test(handle_forged_max_blob_id_returns_error_not_panic)",
        ],

        // ============================================================
        // RESOURCE BOUNDS: construction-time and access-time bounds
        // ============================================================
        // Slot bounds: section36 typed-error test + engine OOB rejection
        // (tests.yaml) + frame allocation-capacity overflow at
        // construction (frame/parts/impl_001_construct.rs).
        "slot_count_bounded" => &[
            "package(vb_core) & test(run_frame_out_of_bounds_slot_access_returns_typed_error)",
            "package(vb_core) & test(eval_load_slot_rejects_out_of_bounds_slot)",
            "package(vb_core) & test(frame_capacity_overflow)",
        ],
        // Step bounds: workflow-level max-steps rejection (section36 +
        // resource-contract validator) + zero-step-count rejection at
        // frame construction (validate_frame_dimensions).
        "step_count_bounded" => &[
            "package(vb_core) & test(budget_rejects_workflow_exceeding_max_steps)",
            "package(vb_core) & test(frame_creation_zero_step_count_returns_invalid_compiled_workflow)",
            "package(vb_core) & test(validate_resource_contract_rejects_max_steps_over_limit)",
        ],
        // Expression stack depth bounded to MAX_EXPRESSION_STACK (64):
        // engine-level overflow/underflow (section36, tests.yaml) plus
        // vb_expr stack-bound checks (100 loads without pop rejected;
        // underflow rejected).
        "expression_stack_bounded" => &[
            "package(vb_core) & test(expression_stack_overflow_detected)",
            "package(vb_core) & test(expression_stack_underflow_detected_on_binary_op_with_one_value)",
            "package(vb_expr) & test(be_check_expr_stack_bound_rejects_100_loads_no_pop)",
            "package(vb_expr) & test(check_expr_stack_bound_rejects_underflow)",
        ],
        // Expression op count bounded to MAX_OPS (256): 300-op program
        // rejected (eval_bounds), directly-constructed over-limit program
        // rejected (expr_eval_tests), exactly-at-boundary program accepted
        // (adversarial boundary test).
        "expression_ops_bounded" => &[
            "package(vb_expr) & test(be_check_expr_stack_bound_rejects_too_many_ops)",
            "package(vb_expr) & test(eval_rejects_directly_constructed_program_exceeding_max_ops)",
            "package(vb_expr) & test(bcm_adv_008_compile_exactly_max_ops_succeeds)",
        ],

        // ============================================================
        // IPC: reject before allocation (frame.rs header validation)
        // ============================================================
        // Header-only inputs: bad magic and oversized payload are
        // rejected by decode before any payload handling
        // (src/frame/tests.rs, tests.yaml).
        "ipc_reject_before_alloc" => &[
            "package(vb_ipc) & test(fuzz_decode_frame_rejects_bad_magic)",
            "package(vb_ipc) & test(fuzz_decode_frame_rejects_oversized_payload)",
            "package(vb_ipc) & test(validate_frame_bounds_rejects_oversized_length)",
        ],
        // GAP: no dedicated allocation-counting test exists. These tests
        // prove the ordering behaviorally: a header-only buffer claiming
        // payload_len=9999 under a limit of 1 yields PayloadTooLarge from
        // bounds validation, which precedes reading/allocating the
        // payload (frame.rs: validate_frame_magic / validate_frame_bounds
        // run before payload access).
        "ipc_no_payload_alloc_on_error" => &[
            "package(vb_ipc) & test(fuzz_decode_frame_rejects_oversized_payload)",
            "package(vb_ipc) & test(validate_frame_bounds_rejects_oversized_length)",
        ],

        // ============================================================
        // STORAGE: record decode order (codec/header.rs)
        // ============================================================
        // Magic/length checked before payload: wrong magic on a full
        // record yields BadMagic; 4-byte magic-only and short inputs
        // yield UnexpectedEof before any payload allocation.
        "record_magic_before_alloc" => &[
            "package(vb_storage) & test(decode_rejects_wrong_magic)",
            "package(vb_storage) & test(decode_rejects_4_byte_magic_only)",
            "package(vb_storage) & test(decode_rejects_input_shorter_than_header)",
        ],
        // CRC/digest checked before trusting the postcard payload
        // (tests.yaml: error_variants_and_bdd; plus codec-level
        // corrupted-header-crc rejection).
        "record_crc_before_trust" => &[
            "package(vb_storage) & test(decode_record_returns_header_checksum_mismatch_on_corrupt_crc)",
            "package(vb_storage) & test(decode_record_returns_payload_digest_mismatch_on_corrupt_payload)",
            "package(vb_storage) & test(decode_rejects_corrupted_header_crc)",
        ],

        // ============================================================
        // JOURNAL: before-dispatch and completion ordering
        // ============================================================
        // ActionScheduled committed before ack (tests.yaml) and the
        // matrix-level rule that no row claims ack before persist.
        "journal_before_dispatch" => &[
            "package(vb_runtime) & test(submit_handler_persists_before_ack)",
            "package(vb_runtime) & test(cancel_persists_before_ack)",
            "package(vb_runtime) & test(no_row_claims_ack_before_persist)",
        ],
        // GAP: the durability matrix encodes ActionCompleted with
        // AckPoint::AfterJournalAppend (do row asserts ActionScheduled +
        // ActionCompleted), and the integration test asserts the row
        // persists before ack; no test asserts ActionCompleted strictly
        // before frame mutation as a separate observable step.
        "action_completion_before_frame_mutation" => &[
            "package(vb_runtime) & test(action_completed_persists_before_ack)",
            "package(vb_runtime) & test(do_row_exists_and_is_correct)",
        ],

        // ============================================================
        // IDEMPOTENCY: key well-formedness and duplicate blocking
        // ============================================================
        // compute_idempotency_key(run, run_attempt, seq, action):
        // deterministic, distinct per component, no overlap collisions
        // (src/engine/action/tests.rs, lib).
        "idempotency_key_well_formed" => &[
            "package(vb_runtime) & test(idempotency_key_is_deterministic)",
            "package(vb_runtime) & test(idempotency_key_differs_for_different_runs)",
            "package(vb_runtime) & test(idempotency_key_differs_for_different_seq)",
            "package(vb_runtime) & test(idempotency_key_differs_for_different_action)",
            "package(vb_runtime) & test(idempotency_key_no_overlap_collision)",
        ],
        // Non-idempotent actions not re-executed during replay:
        // storage recovery, runtime hydration, and workspace-level
        // fault tolerance (tests.yaml).
        "no_duplicate_non_idempotent_effect" => &[
            "package(vb_storage) & test(recovery_error_non_idempotent_action_blocked)",
            "package(vb_runtime) & test(non_idempotent_action_rescheduled_after_completion_is_blocked)",
            "package(velvet-ballistics-workspace-tests) & test(recovery_error_non_idempotent_action_blocked_includes_ids)",
        ],

        // ============================================================
        // COMPILE DIGEST: digest_step_primitive field coverage
        // ============================================================
        // One test per semantic primitive whose fields must change the
        // digest: Repeat (tests/digest_repeat_unit.rs, the fixed case),
        // Collect and Reduce (lib direct_digest_* via
        // digest_step_primitive), ForEach ([[test]]
        // proptest_digest_foreach), Wait (lib wait_digest_unit_tests),
        // Together (lib together_digest), Ask (lib
        // digest_ask_determinism, names digest_step_primitive directly).
        // "Aggregate" in the invariant text maps to Reduce; no separate
        // Aggregate variant exists in StepPrimitiveAst.
        "digest_primitive_coverage" => &[
            "package(vb_compile) & test(test_repeat_max_attempts_changes_digest)",
            "package(vb_compile) & test(test_repeat_body_changes_digest)",
            "package(vb_compile) & test(direct_digest_collect_variable_field)",
            "package(vb_compile) & test(direct_digest_reduce_variable_field)",
            "package(vb_compile) & test(proptest_foreach_input_variation_changes_digest)",
            "package(vb_compile) & test(digest_step_wait_includes_wait_label_when_wait_primitive_is_hashed)",
            "package(vb_compile) & test(test_different_together_configurations_produce_different_digests)",
            "package(vb_compile) & test(digest_step_primitive_hashes_ask_fields_in_deterministic_order_same_source_twice)",
        ],

        // ============================================================
        // SHARD OWNERSHIP
        // ============================================================
        // Each run has exactly one shard owner: shard-level ownership
        // tests (src/shard/lifecycle_tests/chunk_013.rs) plus runtime
        // routing determinism (src/runtime_tests/counters_scheduler_and_queues.rs).
        "single_shard_owner" => &[
            "package(vb_runtime) & test(single_shard_owner)",
            "package(vb_runtime) & test(single_shard_owner_checked_out_run_returns_only_to_owner)",
            "package(vb_runtime) & test(runtime_two_shards_deterministic_routing_same_run_same_shard)",
        ],
        // GAP: no test directly asserts "no global mutable run map".
        // The invariant is structural (Shard owns `runs: IndexMap` as an
        // instance field; Runtime routes via shard_for(run) with no
        // shared map). These routing tests are the closest behavioral
        // evidence: distinct runs may land on distinct shards, and the
        // same run always routes to the same shard.
        "shard_no_global_run_map" => &[
            "package(vb_runtime) & test(runtime_two_shards_different_runs_may_land_on_different_shards)",
            "package(vb_runtime) & test(runtime_two_shards_deterministic_routing_same_run_same_shard)",
        ],

        _ => return None,
    };
    Some(expressions)
}
