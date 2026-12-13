#[must_use]
pub(super) fn filters(id: &str) -> Option<&'static [&'static str]> {
    let expressions: &'static [&'static str] = match id {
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
        "terminal_state_immutable" => &[
            "package(vb_core) & test(terminal_succeeded_state_never_transitions_back_to_running)",
            "package(vb_core) & test(terminal_failed_state_never_transitions_to_succeeded)",
            "package(vb_core) & test(terminal_cancelled_state_never_transitions_to_running)",
            "package(vb_core) & test(state_transition_succeeded_terminal_rejects_running)",
            "package(vb_core) & test(state_transition_cancelled_terminal_rejects_pending)",
            "package(vb_core) & test(is_valid_transition_terminal_rejects_non_same)",
        ],

        "taint_lattice_join_associative" => &[
            "package(vb_core) & test(taint_lattice_join_is_associative)",
            "package(velvet-ballistics-workspace-tests) & test(taint_vs_reference_lattice_laws)",
        ],
        "taint_lattice_join_commutative" => &[
            "package(vb_core) & test(taint_lattice_join_is_commutative)",
            "package(velvet-ballistics-workspace-tests) & test(taint_vs_reference_lattice_laws)",
        ],
        "taint_lattice_join_idempotent" => &[
            "package(velvet-ballistics-workspace-tests) & test(taint_vs_reference_lattice_laws)",
            "package(vb_core) & test(test_idempotent)",
        ],
        "taint_lattice_join_identity" => &[
            "package(vb_core) & test(taint_lattice_clean_is_bottom_element)",
            "package(velvet-ballistics-workspace-tests) & test(taint_vs_reference_lattice_laws)",
        ],
        "secret_never_downgrades" => &[
            "package(vb_core) & test(taint_lattice_secret_is_top_element)",
            "package(vb_core) & test(join_taint_clean_plus_secret_is_secret)",
            "package(vb_core) & test(engine_signal_finished_carries_value_and_taint)",
        ],
        "derived_from_secret_never_downgrades" => &[
            "package(vb_core) & test(join_taint_clean_plus_derived_from_secret_is_derived_from_secret)",
            "package(vb_core) & test(join_taint_derived_from_secret_plus_clean_is_derived_from_secret)",
            "package(velvet-ballistics-workspace-tests) & test(taint_vs_reference_lattice_laws)",
        ],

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

        "handle_validity_checked" => &[
            "package(vb_core) & test(handle_valid_after_insert_symbol)",
            "package(vb_core) & test(handle_valid_after_insert_blob)",
            "package(vb_core) & test(handle_invalid_symbol_on_empty_store_returns_error)",
            "package(vb_core) & test(handle_forged_max_symbol_id_returns_error_not_panic)",
            "package(vb_core) & test(handle_forged_max_blob_id_returns_error_not_panic)",
        ],

        "slot_count_bounded" => &[
            "package(vb_core) & test(run_frame_out_of_bounds_slot_access_returns_typed_error)",
            "package(vb_core) & test(eval_load_slot_rejects_out_of_bounds_slot)",
            "package(vb_core) & test(frame_capacity_overflow)",
        ],
        "step_count_bounded" => &[
            "package(vb_core) & test(budget_rejects_workflow_exceeding_max_steps)",
            "package(vb_core) & test(frame_creation_zero_step_count_returns_invalid_compiled_workflow)",
            "package(vb_core) & test(validate_resource_contract_rejects_max_steps_over_limit)",
        ],
        "expression_stack_bounded" => &[
            "package(vb_core) & test(expression_stack_overflow_detected)",
            "package(vb_core) & test(expression_stack_underflow_detected_on_binary_op_with_one_value)",
            "package(vb_expr) & test(be_check_expr_stack_bound_rejects_100_loads_no_pop)",
            "package(vb_expr) & test(check_expr_stack_bound_rejects_underflow)",
        ],
        "expression_ops_bounded" => &[
            "package(vb_expr) & test(be_check_expr_stack_bound_rejects_too_many_ops)",
            "package(vb_expr) & test(eval_rejects_directly_constructed_program_exceeding_max_ops)",
            "package(vb_expr) & test(bcm_adv_008_compile_exactly_max_ops_succeeds)",
        ],

        "ipc_reject_before_alloc" => &[
            "package(vb_ipc) & test(fuzz_decode_frame_rejects_bad_magic)",
            "package(vb_ipc) & test(fuzz_decode_frame_rejects_oversized_payload)",
            "package(vb_ipc) & test(validate_frame_bounds_rejects_oversized_length)",
        ],
        "ipc_no_payload_alloc_on_error" => &[
            "package(vb_ipc) & test(fuzz_decode_frame_rejects_oversized_payload)",
            "package(vb_ipc) & test(validate_frame_bounds_rejects_oversized_length)",
        ],

        "record_magic_before_alloc" => &[
            "package(vb_storage) & test(decode_rejects_wrong_magic)",
            "package(vb_storage) & test(decode_rejects_4_byte_magic_only)",
            "package(vb_storage) & test(decode_rejects_input_shorter_than_header)",
        ],
        "record_crc_before_trust" => &[
            "package(vb_storage) & test(decode_record_returns_header_checksum_mismatch_on_corrupt_crc)",
            "package(vb_storage) & test(decode_record_returns_payload_digest_mismatch_on_corrupt_payload)",
            "package(vb_storage) & test(decode_rejects_corrupted_header_crc)",
        ],

        "journal_before_dispatch" => &[
            "package(vb_runtime) & test(submit_handler_persists_before_ack)",
            "package(vb_runtime) & test(cancel_persists_before_ack)",
            "package(vb_runtime) & test(no_row_claims_ack_before_persist)",
        ],
        "action_completion_before_frame_mutation" => &[
            "package(vb_runtime) & test(action_completed_persists_before_ack)",
            "package(vb_runtime) & test(do_row_exists_and_is_correct)",
        ],

        "idempotency_key_well_formed" => &[
            "package(vb_runtime) & test(idempotency_key_is_deterministic)",
            "package(vb_runtime) & test(idempotency_key_differs_for_different_runs)",
            "package(vb_runtime) & test(idempotency_key_differs_for_different_seq)",
            "package(vb_runtime) & test(idempotency_key_differs_for_different_action)",
            "package(vb_runtime) & test(idempotency_key_no_overlap_collision)",
        ],
        "no_duplicate_non_idempotent_effect" => &[
            "package(vb_storage) & test(recovery_error_non_idempotent_action_blocked)",
            "package(vb_runtime) & test(non_idempotent_action_rescheduled_after_completion_is_blocked)",
            "package(velvet-ballistics-workspace-tests) & test(recovery_error_non_idempotent_action_blocked_includes_ids)",
        ],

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

        "single_shard_owner" => &[
            "package(vb_runtime) & test(single_shard_owner)",
            "package(vb_runtime) & test(single_shard_owner_checked_out_run_returns_only_to_owner)",
            "package(vb_runtime) & test(runtime_two_shards_deterministic_routing_same_run_same_shard)",
        ],
        "shard_no_global_run_map" => &[
            "package(vb_runtime) & test(runtime_two_shards_different_runs_may_land_on_different_shards)",
            "package(vb_runtime) & test(runtime_two_shards_deterministic_routing_same_run_same_shard)",
        ],

        _ => return None,
    };
    Some(expressions)
}
