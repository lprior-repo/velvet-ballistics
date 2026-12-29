#!/usr/bin/env bash

set -euo pipefail

SCRIPT_ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
source "$SCRIPT_ROOT/scripts/verus-env.sh"
# A direct invocation builds from this checkout. The mutation driver sources
# this script in a fresh shell with its own copy of that same helper.
if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    source "$SCRIPT_ROOT/scripts/build-dst-verus.sh"
    binding_work=$(mktemp -d "${TMPDIR:-/tmp}/vb-binding.XXXXXXXX")
    trap 'rm -rf -- "$binding_work"' EXIT
    build_dst_verus "$SCRIPT_ROOT/Cargo.toml" "$binding_work"
    binding_checker="$binding_work/dst-verus"
fi
check_binding() {
    "$binding_checker" "$@"
}

REPO_ROOT="${1:-$(git rev-parse --show-toplevel)}"
VERIFICATION_DIR="${REPO_ROOT}/verification/verus"
# "wiring" checks only how production uses the proved functions and runs no
# proof. The mutation gate uses it for mutants that change a caller.
MODE="${2:-all}"

if [[ ! -d "${VERIFICATION_DIR}" ]]; then
    echo "ERROR: ${VERIFICATION_DIR} does not exist"
    exit 2
fi

strong_files=()

verify_queue_selection() {
    local proof="$1" writer="$REPO_ROOT/crates/vb_storage/src/queue/writer/group"
    local body="$writer/selection.rs"
    local queue="$REPO_ROOT/crates/vb_storage/src/queue"
    check_binding writer "$queue/mod.rs" "$queue/writer.rs" "$queue/writer/flush.rs" || return 1
    check_binding source queue "$writer.rs" "$proof" "$body" || return 1
    verify_production_body queue "$proof" "$body" \
        initial commit retire restart selection::select_group select_and_commit mixed_run_projection
}

verify_shard_reservations() {
    local proof="$1" budget="$REPO_ROOT/crates/vb_core/src/budget"
    local body="$budget/dimension.rs"
    check_binding source reservation "$budget.rs" "$proof" "$body" || return 1
    verify_production_body reservation "$proof" "$body" \
        dimension::add_dim dimension::sub_dim dimension::fits reserve reserve_and_release
}

verify_timer_authority() {
    local proof="$1" shard="$REPO_ROOT/crates/vb_runtime/src/shard"
    local body="$shard/timer_authority.rs"
    check_binding source timer "$shard/mod.rs" "$proof" "$body" || return 1
    verify_production_body timer "$proof" "$body" \
        authority::next_generation authority::matches_generation authority::journal_generation \
        rearm exhausted journal_rearm
}

verify_frame_marks() {
    local proof="$1" frame="$REPO_ROOT/crates/vb_core/src/frame"
    local body="$frame/transition.rs"
    check_binding source frame "$frame.rs" "$proof" "$body" || return 1
    verify_production_body frame "$proof" "$body" \
        transition::is_valid_step_state_transition transition::mark ordinary_marks checked_mark
}

verify_production_body() {
    local label="$1" proof="$2" body="$3" result
    shift 3
    if grep -Eq 'assume_specification|external_body|verifier::external|assume[[:space:]]*[(]|axiom' "$proof" "$body"; then
        echo "ERROR: unsupported $label proof assumption" >&2
        return 1
    fi
    [[ $MODE != wiring ]] || return 0
    result=$(verus --no-cheating --crate-type=lib --output-json "$proof") || {
        echo "ERROR: $label Verus invocation failed" >&2
        return 1
    }
    check_binding report "$label" "$proof" "$@" <<<"$result"
}

verify_queue_selection "$VERIFICATION_DIR/queue_crash.rs"
strong_files+=("verification/verus/queue_crash.rs")
verify_shard_reservations "$VERIFICATION_DIR/shard_reservations.rs"
strong_files+=("verification/verus/shard_reservations.rs")
verify_timer_authority "$VERIFICATION_DIR/timer_authority.rs"
strong_files+=("verification/verus/timer_authority.rs")
verify_frame_marks "$VERIFICATION_DIR/frame_marks.rs"
strong_files+=("verification/verus/frame_marks.rs")
stop="$REPO_ROOT/crates/vb_runtime/src/shard/lifecycle"
proof="$VERIFICATION_DIR/cancel_kill_lattice.rs"
check_binding source terminal "$stop.rs" "$proof" "$stop/terminal.rs"
verify_production_body terminal "$proof" "$stop/terminal.rs" \
    terminal::decide terminal::batch single_winner terminal_rows
strong_files+=("verification/verus/cancel_kill_lattice.rs")
runtime="$REPO_ROOT/crates/vb_runtime/src/shard"
proof="$VERIFICATION_DIR/ipc_runtime_transitions.rs"
check_binding source runtime "$runtime/mod.rs" "$proof" "$runtime/types/runtime_state.rs"
verify_production_body runtime "$proof" "$runtime/types/runtime_state.rs" \
    runtime_state::RuntimeEvent::target runtime_state::RuntimeEvent::is_terminal \
    runtime_state::RuntimeEvent::is_resumable runtime_state::RuntimeState::is_resumable classify resumable_after
strong_files+=("verification/verus/ipc_runtime_transitions.rs")
action="$REPO_ROOT/crates/vb_core/src/action"
proof="$VERIFICATION_DIR/retry_attempt.rs"
check_binding source retry "$action.rs" "$proof" "$action/retry.rs"
verify_production_body retry "$proof" "$action/retry.rs" \
    retry::valid_ticket retry::can_advance retry::next_attempt advance replay_agrees
strong_files+=("verification/verus/retry_attempt.rs")
admission="$REPO_ROOT/crates/vb_runtime/src/recovery/full/admission"
proof="$VERIFICATION_DIR/ipc_strict_admission.rs"
check_binding source identity "$admission.rs" "$proof" "$admission/identity.rs"
verify_production_body identity "$proof" "$admission/identity.rs" \
    identity::validate recovery_authority first_refusal
strong_files+=("verification/verus/ipc_strict_admission.rs")
storage="$REPO_ROOT/crates/vb_storage/src"
proof="$VERIFICATION_DIR/unsupported_recovery_state.rs"
check_binding source recovery "$storage/lib.rs" "$proof" "$storage/recovery/types/unsupported.rs"
verify_production_body recovery "$proof" "$storage/recovery/types/unsupported.rs" \
    production::UnsupportedRecoveryState::is_fully_supported production::UnsupportedRecoveryState::union \
    production::RecoveryCannotResumeState::is_resumable resume_requires_every_component \
    fully_supported_exactly_means_no_unsupported_dimensions union_supports_exactly_when_both_inputs_do \
    union_never_clears_either_input unsupported_union_laws supported_is_neutral
strong_files+=("verification/verus/unsupported_recovery_state.rs")
proof="$VERIFICATION_DIR/retry_identity.rs"
kernel="$storage/recovery/retry_identity_kernel.rs"
check_binding source retry_identity "$storage/recovery/retry_authority.rs" "$proof" "$kernel"
verify_production_body retry_identity "$proof" "$kernel" production::accepts retry_identity_contract
strong_files+=("verification/verus/retry_identity.rs")
core="$REPO_ROOT/crates/vb_core/src"
proof="$VERIFICATION_DIR/step_state_machine.rs"
check_binding source signal_mark "$core/engine/step.rs" "$proof" "$core/engine/signals/outcome.rs"
verify_production_body signal_mark "$proof" "$core/engine/signals/outcome.rs" outcome::requested_mark apply_signal
strong_files+=("verification/verus/step_state_machine.rs")
proof="$VERIFICATION_DIR/step_budget.rs"
check_binding source step_budget "$core/engine/signals.rs" "$proof" "$core/engine/signals/budget.rs"
verify_production_body step_budget "$proof" "$core/engine/signals/budget.rs" \
    budget::capped budget::take bounded_drive refused_preserves_state
strong_files+=("verification/verus/step_budget.rs")
proof="$VERIFICATION_DIR/taint_lattice.rs"
check_binding source taint "$core/lib.rs" "$proof" "$core/value/taint.rs"
verify_production_body taint "$proof" "$core/value/taint.rs" \
    production::join_taint production::carries_secret a_secret_stays_a_secret rank_ordering associative commutative idempotent identity never_downgrades \
    least_upper_bound secret_is_top clean_secret_preserves_secret clean_derived_preserves_derived
strong_files+=("verification/verus/taint_lattice.rs")

proof="$VERIFICATION_DIR/ipc_capacity_bounds.rs"
ipc="$REPO_ROOT/crates/vb_ipc/src"
check_binding source payload "$ipc/bounded.rs" "$proof" "$ipc/bounded/limits.rs"
verify_production_body payload "$proof" "$ipc/bounded/limits.rs" \
    limits::check admission increasing_limit
strong_files+=("verification/verus/ipc_capacity_bounds.rs")

# A proof whose kernel is a file of its own. The pins in callers/<proof>.rs hold
# every production function that uses the kernel.
verify_kernel() {
    local proof="$VERIFICATION_DIR/$1.rs" pins="$VERIFICATION_DIR/callers/$1.rs"
    local caller="$REPO_ROOT/crates/$2" body="$REPO_ROOT/crates/$3"
    shift 3
    check_binding source kernel "$caller" "$proof" "$body" || return 1
    check_binding callers "$REPO_ROOT" "$pins" "$body" || return 1
    verify_production_body kernel "$proof" "$body" "$@" || return 1
    strong_files+=("${proof#"$REPO_ROOT"/}")
    pinned+=("${pins#"$REPO_ROOT"/}")
    # Only the mutation driver requests a record of the exact pairs that passed.
    if [[ ${record_verified_pairs:-0} == 1 ]]; then
        printf '%s\t%s\n' "$pins" "$body" >&3
    fi
}

pinned=()
verify_kernel source_store vb_runtime/src/recovery/full/product.rs vb_runtime/src/recovery/full/product/source_store.rs \
    source_store::needs_source materialized
verify_kernel checkpoint_fit vb_runtime/src/runtime/checkpoint_startup.rs vb_runtime/src/runtime/checkpoint_startup/fit.rs \
    fit::fits fit::boundary accepted_cut
verify_kernel checkpoint_choice vb_runtime/src/runtime/checkpoint_startup.rs vb_runtime/src/runtime/checkpoint_startup/choice.rs \
    choice::use_image choice::retry_full authoritative retry
verify_kernel scalar_sequence vb_storage/src/recovery/complete_scalar/driver/events.rs vb_storage/src/recovery/complete_scalar/driver/events/row_sequence.rs \
    row_sequence::follows advance
verify_kernel scalar_prefix vb_storage/src/recovery/complete_scalar/driver/events.rs vb_storage/src/recovery/complete_scalar/driver/events/prefix_barrier.rs \
    prefix_barrier::after_row scan
verify_kernel recovered_evidence vb_runtime/src/recovery/full/admission.rs vb_runtime/src/recovery/full/admission/evidence.rs \
    evidence::current evidence::policy admissible
verify_kernel replay_ending vb_storage/src/recovery/replay/core/full/terminal.rs vb_storage/src/recovery/replay/core/full/terminal/ending.rs \
    ending::eligible latest
verify_kernel encoding_policy vb_http/src/transport.rs vb_http/src/transport/encoding_policy.rs encoding_policy::identity headers
verify_kernel poll_policy vb_ipc/src/server/mod.rs vb_ipc/src/server/poll_policy.rs poll_policy::mode poll_policy::earlier poll_policy::replace earliest turn
verify_kernel submission_identity vb_ipc/src/server/handlers/mod.rs vb_ipc/src/server/handlers/submission_identity.rs submission_identity::matches_digest retries
verify_kernel submit_policy vb_ipc/src/server/handlers/mod.rs vb_ipc/src/server/handlers/submit_policy.rs submit_policy::accepts stages
verify_kernel answer_ticket vb_ipc/src/server/mod.rs vb_ipc/src/server/answer_ticket.rs answer_ticket::valid answer_ticket::step answer_ticket::decode no_alias
verify_kernel projection_policy vb_http/src/lib.rs vb_http/src/projection_policy.rs projection_policy::select first_json projection_policy::countable project
verify_kernel limit_policy vb_http/src/lib.rs vb_http/src/limit_policy.rs limit_policy::bounded limit_policy::deadline configuration limit_policy::on_time expiry limit_policy::fits capture
verify_kernel origin_policy vb_http/src/transport.rs vb_http/src/transport/origin_policy.rs origin_policy::permits retries
verify_kernel flag_policy vb_ipc/src/lib.rs vb_ipc/src/flag_policy.rs flag_policy::classify accepted_prefix
verify_kernel status_byte vb_storage/src/lib.rs vb_storage/src/status_byte.rs status_byte::header_status status_byte::index_status_allowed overlap
verify_kernel key_guard vb_storage/src/keys/mod.rs vb_storage/src/keys/key_guard.rs key_guard::usable_run valid_batch
verify_kernel retained_identity vb_storage/src/inputs/mod.rs vb_storage/src/inputs/retained_identity.rs retained_identity::retained compare
verify_kernel payload_bound vb_storage/src/lib.rs vb_storage/src/payload_bound.rs payload_bound::fits_payload readable_prefix
verify_kernel event_parity vb_storage/src/lib.rs vb_storage/src/event_parity.rs event_parity::parity event_parity::valid_event decode_prefix
verify_kernel receipt_guard vb_storage/src/lib.rs vb_storage/src/receipt_guard.rs receipt_guard::room receipt_guard::bounded receipt_guard::intact receipt_guard::reusable replayable
verify_kernel stage_limit vb_storage/src/lib.rs vb_storage/src/stage_limit.rs stage_limit::within stage_limit::accumulate stage_limit::visible stage
verify_kernel input_projection vb_storage/src/lib.rs vb_storage/src/input_projection.rs input_projection::projection input_projection::bundle_status input_projection::intact input_projection::owner_matches restore_prefix
verify_kernel ticket_guard vb_storage/src/lib.rs vb_storage/src/ticket_guard.rs ticket_guard::in_capacity ticket_guard::successor ticket_guard::timely ticket_guard::attested retry_chain
verify_kernel policy_owner vb_storage/src/lib.rs vb_storage/src/policy_owner.rs policy_owner::matches_owner forward
verify_kernel admission_layout vb_storage/src/lib.rs vb_storage/src/admission_layout.rs admission_layout::layout admission_layout::fields reencode
verify_kernel event_route vb_storage/src/lib.rs vb_storage/src/event_route.rs event_route::legacy_route event_route::route event_route::affects_state latest
verify_kernel decode_path vb_storage/src/lib.rs vb_storage/src/decode_path.rs decode_path::ordinary decode_path::stable decode_path::legacy prefix
verify_kernel register_policy vb_storage/src/lib.rs vb_storage/src/register_policy.rs register_policy::shape register_policy::contract register_policy::identity register_policy::evidence register_policy::recovery register_policy::scoped grants
verify_kernel pack_list vb_storage/src/lib.rs vb_storage/src/pack_list.rs pack_list::populated pack_list::ordered pack_list::complete pack_list::envelope unique
verify_kernel submission_policy vb_storage/src/lib.rs vb_storage/src/submission_policy.rs submission_policy::exact_grants submission_policy::requirement authorize_prefix
verify_kernel row_binding vb_storage/src/lib.rs vb_storage/src/row_binding.rs row_binding::bound verify_chain
verify_kernel magic_owner vb_storage/src/lib.rs vb_storage/src/magic_owner.rs magic_owner::accepts family_prefix
verify_kernel digest_binding vb_storage/src/lib.rs vb_storage/src/digest_binding.rs digest_binding::newer digest_binding::candidate digest_binding::bound_artifact newest
verify_kernel index_identity vb_storage/src/lib.rs vb_storage/src/index_identity.rs index_identity::same_owner index_identity::same_field index_identity::identify consistent_prefix
verify_kernel trim_scope vb_storage/src/keys/mod.rs vb_storage/src/keys/trim_scope.rs trim_scope::owns_key trim_scope::before_snapshot trim_scope::count_event scan
verify_kernel batch_shape vb_storage/src/queue/writer/group.rs vb_storage/src/queue/writer/group/batch_shape.rs batch_shape::admission batch_shape::batch_head batch_shape::group_at batch_shape::singleton stage
verify_kernel schema_transition vb_storage/src/compat.rs vb_storage/src/compat/schema_transition.rs schema_transition::transition schema_transition::live_refusal live_chain
verify_kernel admission_binding vb_storage/src/inputs/mod.rs vb_storage/src/inputs/admission_binding.rs admission_binding::matches_record scan
verify_kernel submission_origin vb_storage/src/inputs/submission.rs vb_storage/src/inputs/submission/submission_origin.rs submission_origin::has_started first_eligible
verify_kernel storage_submission_identity vb_storage/src/inputs/submission.rs vb_storage/src/inputs/submission/storage_submission_identity.rs storage_submission_identity::coherent reissue
verify_kernel workflow_progress vb_core/src/workflow/forward_edges.rs vb_core/src/workflow/forward_edges/progress.rs progress::advances accepts_path
verify_kernel workflow_intervals vb_core/src/workflow/loop_regions.rs vb_core/src/workflow/loop_regions/interval.rs interval::covers interval::compatible shared_step nested_chain
verify_kernel workflow_limits vb_core/src/workflow/mod.rs vb_core/src/workflow/compile_limits.rs compile_limits::fits_count compile_limits::fits_amount compile_limits::positive contract_chain budget_chain
verify_kernel workflow_bundle vb_core/src/root_bundle.rs vb_core/src/root_bundle/bundle_limits.rs bundle_limits::bound_to bundle_limits::blob_cap bundle_limits::admits restore revalidate bundle_limits::before partition
verify_kernel workflow_lanes vb_core/src/workflow/mod.rs vb_core/src/workflow/lane_order.rs lane_order::interior lane_order::tighten lane_order::in_lane sibling_scan order_independent
verify_kernel workflow_input_bounds vb_core/src/workflow/mod.rs vb_core/src/workflow/input_bounds.rs input_bounds::accepts input_bounds::empty input_bounds::negative endpoints lengths
verify_kernel workflow_facts vb_core/src/workflow/slot_flow/mod.rs vb_core/src/workflow/slot_flow/fact_policy.rs fact_policy::readable fact_policy::compatible_kinds fact_policy::conflicts merged_read constant_chain
verify_kernel workflow_lifecycle vb_core/src/workflow/mod.rs vb_core/src/workflow/lifecycle_policy.rs lifecycle_policy::permits terminal_commands resume_never_writes_a_journal_row retry_excludes_cancel
verify_kernel workflow_peaks vb_core/src/workflow/mod.rs vb_core/src/workflow/peak_policy.rs peak_policy::effective peak_policy::peak peak_policy::accounted capacity_chain sibling_order root_once peak_policy::accumulate parent_charge
verify_kernel workflow_loops vb_core/src/workflow/mod.rs vb_core/src/workflow/loop_policy.rs loop_policy::paired loop_policy::enters loop_policy::exits loop_policy::supported repeat_endpoints error_detour loop_policy::owns nesting
verify_kernel workflow_profile vb_core/src/workflow/mod.rs vb_core/src/workflow/profile_policy.rs profile_policy::needs_analysis profile_policy::detect profile_scan
verify_kernel workflow_source vb_core/src/workflow/mod.rs vb_core/src/workflow/source_policy.rs source_policy::accommodates source_policy::consistent source_policy::ordered ordered_names table_capacity one_declaration
verify_kernel workflow_targets vb_core/src/workflow/mod.rs vb_core/src/workflow/target_policy.rs target_policy::available target_policy::routed target_policy::distinct continuation split fallback_only
verify_kernel workflow_visit vb_core/src/root_bundle/graph.rs vb_core/src/root_bundle/graph/visit_policy.rs visit_policy::classify revisit
verify_kernel workflow_scope vb_core/src/workflow/mod.rs vb_core/src/workflow/scope_policy.rs scope_policy::same_lane scope_policy::belongs scope_policy::covered scope_policy::ready same_owner join_ready scope_policy::needs_backedge ordinary_path first_wrapper
verify_kernel workflow_schema vb_core/src/workflow/mod.rs vb_core/src/workflow/schema_policy.rs schema_policy::omittable schema_policy::unambiguous schema_policy::applicable default_choice keyword_chain
verify_kernel workflow_secrets vb_core/src/workflow/mod.rs vb_core/src/workflow/secret_policy.rs secret_policy::untouched secret_policy::root_valid root_phases protected_writes secret_policy::changes secret_policy::moves round_trip
verify_kernel workflow_pair vb_core/src/workflow/mod.rs vb_core/src/workflow/pair_policy.rs pair_policy::plain pair_policy::linked before_join
verify_kernel workflow_stack vb_core/src/workflow/mod.rs vb_core/src/workflow/stack_policy.rs stack_policy::observe stack_policy::exact exact_peak
verify_kernel choice_peak vb_core/src/budget/concurrent/mod.rs vb_core/src/budget/concurrent/choice_peak.rs \
    choice_peak::peak choice_peak::shape arbitrary_choice shape_reordered
verify_kernel record_binding vb_core/src/manual_gate.rs vb_core/src/manual_gate/record_binding.rs \
    record_binding::same_gate record_binding::paired record_binding::extend compare no_repair
verify_kernel evidence_check vb_storage/src/admission/verification.rs vb_storage/src/admission/verification/evidence_check.rs \
    evidence_check::supported evidence_check::checksum evidence_check::bindings reconstruct_then_compare recheck_strict
verify_kernel submission_tag vb_storage/src/admission.rs vb_storage/src/admission/submission_tag.rs \
    submission_tag::current submission_tag::publish classify_then_submit
verify_kernel policy_layer vb_runtime/src/policy.rs vb_runtime/src/policy/policy_layer.rs \
    policy_layer::select reconfigure
verify_kernel admission_route vb_runtime/src/admission.rs vb_runtime/src/admission/admission_route.rs \
    admission_route::required budget_then_artifact
verify_kernel receipt_check vb_runtime/src/manual_gate.rs vb_runtime/src/manual_gate/receipt_check.rs \
    receipt_check::plain receipt_check::bound rebind wrong_run
verify_kernel participants vb_runtime/src/manual_gate.rs vb_runtime/src/manual_gate/participants.rs \
    participants::check participants::submitted open_then_decide
verify_kernel gate_replay vb_runtime/src/manual_gate.rs vb_runtime/src/manual_gate/gate_replay.rs \
    gate_replay::opening gate_replay::separated gate_replay::delegated gate_replay::distinct gate_replay::terminal delegate_then_approve timeout_after_delegation
verify_kernel receipt_shape vb_core/src/manual_gate.rs vb_core/src/manual_gate/receipt_shape.rs \
    receipt_shape::issuable receipt_shape::field receipt_shape::bound issue_and_bind replay_shape
verify_kernel gate_identity vb_core/src/manual_gate.rs vb_core/src/manual_gate/gate_identity.rs \
    gate_identity::canonical gate_identity::text gate_identity::display gate_identity::identified gate_identity::binding bound_request raise_risk
verify_kernel loop_width vb_core/src/budget/concurrent/mod.rs vb_core/src/budget/concurrent/loop_width.rs \
    loop_width::width loop_width::passes loop_width::active nested legacy_child
verify_kernel lane_bounds vb_core/src/budget/concurrent/mod.rs vb_core/src/budget/concurrent/lane_bounds.rs \
    lane_bounds::forward lane_bounds::inside lane_bounds::nonempty lane_bounds::stops lane_bounds::end lane_bounds::ordinary lane_path finish_lane
verify_kernel graph_domain vb_core/src/budget.rs vb_core/src/budget/graph_domain.rs \
    graph_domain::in_range graph_domain::compose_gathers append_node
verify_kernel budget_bounds vb_core/src/budget.rs vb_core/src/budget/budget_bounds.rs \
    budget_bounds::within budget_bounds::positive tighten two_ceilings
verify_kernel delivery_settlement vb_runtime/src/shard/mod.rs vb_runtime/src/shard/delivery.rs \
    delivery::settle delivery::cancel_request drain torn_refusal_stops cancel_flood
verify_kernel listener_policy vb_ipc/src/server/mod.rs vb_ipc/src/server/listener_policy.rs \
    listener_policy::next accept_turn
verify_kernel startup_policy velvet_ballistics/src/ipc_serve/startup.rs \
    velvet_ballistics/src/ipc_serve/startup_policy.rs startup_policy::next start expiry_happens_once
verify_kernel parallel_ledger vb_runtime/src/recovery/full/frame_counters.rs \
    vb_runtime/src/recovery/full/parallel_ledger.rs parallel_ledger::after recover
# Recovery must compile the same decision type and authorization rule exported by core.
check_binding source kernel "$REPO_ROOT/crates/vb_core/src/manual_gate.rs" \
    "$VERIFICATION_DIR/recovery_authorization.rs" "$REPO_ROOT/crates/vb_core/src/manual_gate/gate_decision.rs"
check_binding source kernel "$REPO_ROOT/crates/vb_core/src/manual_gate.rs" \
    "$VERIFICATION_DIR/recovery_authorization.rs" "$REPO_ROOT/crates/vb_core/src/manual_gate/authorization.rs"
verify_kernel recovery_authorization vb_runtime/src/manual_gate.rs vb_runtime/src/manual_gate/recovery_authorization.rs \
    recovery_authorization::recovery_authorization_kind recovery_authorization::authorize_recovered recovered_decision_selects_authorization_kind authorize_recovered_decision
verify_kernel gate_authorization vb_core/src/manual_gate.rs vb_core/src/manual_gate/authorization.rs \
    authorization::authorize authorization::separation_applies no_self_approval break_glass_waives_role_only
verify_kernel lane_rearm vb_core/src/engine/signals.rs vb_core/src/engine/signals/lane_rearm.rs \
    lane_rearm::lane_rearm rearm
verify_kernel resume_decision vb_runtime/src/shard/mod.rs vb_runtime/src/shard/resume_decision.rs \
    resume_decision::resume_decision decide live_suspension_is_never_driven
verify_kernel startup_discovery_decision vb_storage/src/journal/startup_discovery.rs \
    vb_storage/src/journal/startup_discovery/decision.rs decision::judge live_runs damage_is_seen_first
verify_kernel tick_row_budget vb_runtime/src/engine/drive/loop_step.rs \
    vb_runtime/src/engine/drive/tick_rows.rs tick_rows::may_start_step tick_rows::tick_row_limit \
    tick_rows::units_within gate_admits_exactly_when_worst_case_fits trailer_rows_always_fit
verify_kernel handler_chain vb_core/src/engine/signals.rs vb_core/src/engine/signals/handler_chain.rs \
    handler_chain::chain_step rearm_bounds::owns_failure rearm_bounds::advances recovered serial_owner
verify_kernel shard_turns vb_runtime/src/shard/mod.rs vb_runtime/src/shard/turn.rs \
    turn::next_class turn::passed_after serve_history
verify_kernel connection_policy vb_ipc/src/server/mod.rs vb_ipc/src/server/connection_policy.rs \
    connection_policy::room connection_policy::starts_clock take_in frame_clock
verify_kernel value_charge vb_core/src/value_store.rs vb_core/src/value_store/charge.rs \
    charge::within charge::entry_bytes charge::height_over fill nest
verify_kernel frame_pool_keep vb_runtime/src/frame_pool.rs vb_runtime/src/frame_pool/keep.rs \
    keep::on_release release sum prefix
verify_kernel run_attempt vb_storage/src/recovery/mod.rs vb_storage/src/recovery/run_attempt_kernel.rs \
    run_attempt_kernel::start run_attempt_kernel::fail run_attempt_kernel::grant run_attempt_kernel::rewound \
    step legal_prefix replay rewind
verify_kernel fencing_kernel vb_runtime/src/shard/mod.rs vb_runtime/src/shard/fencing_kernel.rs \
    fencing_kernel::next_fence fencing_kernel::restored_counter fencing_kernel::may_act earlier_fences_are_refused next_fence_is_exact recovered_fence_exceeds_both
verify_kernel failure_kernel vb_runtime/src/shard/mod.rs vb_runtime/src/shard/failure_kernel.rs \
    failure_kernel::failure_batch failure_kernel::retry_offer failure_kernel::retry_executed \
    failure_batch_is_exact retry_offer_is_exact
verify_kernel step_edge vb_core/src/workflow/mod.rs vb_core/src/workflow/step_edge.rs \
    step_edge::step_edge_allowed replay
verify_kernel value_store_invariant vb_core/src/value_store.rs vb_core/src/value_store/arena_cap.rs \
    arena_cap::has_room insert_each
verify_kernel step_offset vb_core/src/ids/mod.rs vb_core/src/ids/offset.rs offset::forward walk
verify_kernel replay_sequence vb_storage/src/codec/mod.rs vb_storage/src/codec/sequence.rs \
    sequence::judge sequence::successor sequence::one_number replay read_journal read_history
verify_kernel idempotency_decision vb_storage/src/admission.rs vb_storage/src/admission/repeat_safety.rs \
    repeat_safety::admits admit_artifact
verify_kernel recovery_verification vb_storage/src/recovery/types/mod.rs \
    vb_storage/src/recovery/types/cannot_resume_reason.rs \
    unsupported::RecoveryCannotResumeState::priority_class resume_verdict
verify_kernel capability_artifact_model vb_runtime/src/admission.rs vb_runtime/src/admission/decision.rs \
    decision::digests decision::certificate_is_current decision::grants_nothing_extra admit_run
verify_kernel idempotency_replay_tracker vb_storage/src/recovery/retry_authority.rs \
    vb_storage/src/recovery/invocation_kernel.rs invocation::may_issue_again invocation::settled \
    invocation::attempt_follows invocation::continues invocation::dispatches \
    invocation::operator_reset invocation::scalar_reset scalar_reissue reissued_after_failure \
    invocation::look_back crossed_loop issued_again calls_of_a_step
verify_kernel error_parity vb_compile/src/mod_compile_lowering/canonical_branch_body.rs \
    vb_compile/src/mod_compile_lowering/generic_body_values.rs \
    production::keep_last production::strip_type production::checked_sum

verify_kernel action_record vb_storage/src/recovery/types/replay.rs vb_storage/src/recovery/action_record_kernel.rs \
    record::compare record::schedule record::complete record::may_grant_retry replay
verify_kernel run_frame_invariant vb_core/src/frame.rs vb_core/src/frame/dimensions.rs \
    dimensions::fresh dimensions::reuse serve
verify_kernel replay_push_limit vb_storage/src/journal/replay.rs vb_storage/src/journal/replay/push_limit.rs \
    push_limit::push push_limit::has_place read_rows
verify_kernel batch_bytes vb_storage/src/batch/mod.rs vb_storage/src/batch/stage_guard.rs stage_guard::grow stage
# default_lifetime_seconds also fills a constant of the default policy; no pin covers that.
check_binding source kernel "$REPO_ROOT/crates/vb_core/src/budget.rs" \
    "$VERIFICATION_DIR/budget_finalize.rs" "$REPO_ROOT/crates/vb_core/src/budget/retry_envelope.rs"
verify_kernel budget_finalize vb_core/src/budget.rs vb_core/src/budget/finalize.rs \
    finalize::limits finalize::default_lifetime_seconds budget_limits \
    retry_envelope::factor retry_envelope::limits retry_envelope::mixed retry_limits

verify_kernel runtime_quota vb_runtime/src/quota.rs vb_runtime/src/quota/account.rs \
    account::reserve account::release account::limit_holds serve no_false_refusal
verify_kernel ticket_authority vb_runtime/src/shard/mod.rs vb_runtime/src/shard/ticket_kernel.rs \
    ticket_kernel::judge_attempt ticket_kernel::in_bounds ticket_kernel::scheduled_attempt ticket_kernel::recorded_attempt ticket_kernel::from_earlier_run_attempt ticket_kernel::from_earlier_action_attempt ticket_kernel::closes_step serve close_once stale_is_behind
verify_kernel queue_room vb_storage/src/queue/writer.rs vb_storage/src/queue/writer/pending_room.rs \
    pending_room::hold pending_room::retire pending_room::places pending_room::charge_batch serve reserve
verify_kernel gate_window vb_runtime/src/manual_gate.rs vb_runtime/src/manual_gate/window.rs \
    window::moment one_outcome no_deadline_no_decision
verify_kernel retry_backoff vb_runtime/src/engine/retry_math.rs vb_runtime/src/engine/retry_math/backoff.rs \
    backoff::doubled backoff::tries backoff::next_try delay walk
verify_kernel journal_ledger vb_runtime/src/shard/mod.rs vb_runtime/src/shard/journal_ledger.rs \
    journal_ledger::advance journal_ledger::over_budget write retry_timer
verify_kernel run_limits vb_runtime/src/shard/mod.rs vb_runtime/src/shard/run_limits.rs \
    run_limits::within run_limits::retries_within run_limits::steps_for_tick may_go_on redrive attempts_allowed run
verify_kernel migration_merge vb_runtime/src/shard/types/migration/index_plan.rs vb_runtime/src/shard/types/migration/merge_kernel.rs \
    merge_kernel::merge merge_kernel::lower merge_kernel::queues_fit travel fits
verify_kernel snapshot_tail vb_storage/src/recovery/hydrate/mod.rs vb_storage/src/recovery/hydrate/tail_kernel.rs \
    tail_kernel::tail_row follows
verify_kernel run_lifetime vb_core/src/budget/lifetime.rs vb_core/src/budget/lifetime_kernel.rs \
    lifetime_kernel::deadline lifetime_kernel::is_over first_overdue
verify_kernel queue_depth vb_runtime/src/shard/mod.rs vb_runtime/src/shard/queue_depth.rs \
    queue_depth::tighter queue_depth::one_more queue_depth::one_less serve order
verify_kernel checkpoint_due vb_runtime/src/shard/mod.rs vb_runtime/src/shard/checkpoint_due.rs \
    checkpoint_due::due checkpoint_due::end eligible slice
verify_kernel await_deadline vb_runtime/src/shard/mod.rs vb_runtime/src/shard/await_deadline.rs \
    await_deadline::due_at await_deadline::remaining_ms restart_keeps_the_deadline two_restarts_do_not_add_up any_clock_is_bounded
verify_kernel action_key vb_core/src/action/ticket.rs vb_core/src/action/key_round.rs \
    key_round::absorb near_multiples_differ one_sequence_number_never_shares_a_key
verify_kernel issued_actions vb_runtime/src/shard/mod.rs vb_runtime/src/shard/issued.rs \
    issued::after issued::goes_on a_ticket_counts_once passes_of_a_loop_are_all_counted a_retry_costs_a_unit_and_no_ticket \
    every_dispatch_is_counted_once every_call_starts_at_one
verify_kernel older_limits vb_core/src/budget.rs vb_core/src/budget/older_limits.rs \
    older_limits::held older_limits::actions older_limits::steps a_healthy_record_covers_the_plan a_foreign_record_stands \
    an_older_run_is_held_like_a_new_one raising_twice_is_raising_once
verify_kernel recovered_attempt vb_runtime/src/runtime/recovery_product.rs vb_runtime/src/runtime/recovery_product/attempt_kernel.rs \
    attempt_kernel::first attempt_kernel::follow attempt_kernel::settled attempt_kernel::grant attempt_kernel::run_on attempt_kernel::complete read
verify_kernel generation_range vb_runtime/src/shard/mod.rs vb_runtime/src/shard/generation_range.rs \
    generation_range::of_shard two_shards
verify_kernel retry_tail vb_runtime/src/runtime/retry_recovery/validation.rs vb_runtime/src/runtime/retry_recovery/validation/tail_kernel.rs \
    tail_kernel::after tail_kernel::may_run tail_kernel::is_next read
verify_kernel append_baseline vb_storage/src/journal/mod.rs vb_storage/src/journal/append_baseline.rs \
    append_baseline::baseline append_baseline::may_append append stays
verify_kernel append_place vb_storage/src/journal/mod.rs vb_storage/src/journal/append_place.rs \
    append_place::continues append_place::has_room append first_after trimmed_room
verify_kernel history_room vb_runtime/src/shard/mod.rs vb_runtime/src/shard/history_room.rs \
    history_room::may_serve serve
verify_kernel replay_attempt vb_storage/src/recovery/replay/mod.rs vb_storage/src/recovery/replay/attempt_kernel.rs \
    attempt_kernel::or_first attempt_kernel::is_stale attempt_kernel::steps_back replay
verify_kernel collect_identity vb_runtime/src/primitives/collect.rs vb_runtime/src/primitives/collect/page_identity.rs \
    page_identity::same_run page_identity::same_slot page_identity::same_page replay_prefix
verify_kernel iteration_bounds vb_runtime/src/primitives/mod.rs vb_runtime/src/primitives/iteration_bounds.rs \
    iteration_bounds::admits iteration_bounds::has_item suffix
verify_kernel lane_limits vb_runtime/src/engine/execute/mod.rs vb_runtime/src/engine/execute/lane_limits.rs \
    lane_limits::fits lane_limits::pending lane_limits::smaller drain
verify_kernel loop_guards vb_runtime/src/engine/drive/mod.rs vb_runtime/src/engine/drive/loop_guards.rs \
    loop_guards::ordered loop_guards::backedge loop_guards::contains loop_guards::completed loop_guards::may_enter loop_guards::consistent reset_range nested together
verify_kernel evidence_route vb_runtime/src/engine/drive/mod.rs vb_runtime/src/engine/drive/evidence_route.rs \
    evidence_route::iteration evidence_route::emit evidence_route::local emissions body_prefix
verify_kernel action_bounds vb_core/src/action.rs vb_core/src/action/action_bounds.rs \
    action_bounds::payload action_bounds::declared action_bounds::addressable action_bounds::reported action_bounds::incrementable batch
verify_kernel query_bounds vb_runtime/src/lib.rs vb_runtime/src/queries/query_bounds.rs \
    query_bounds::clamp_set_aside_limit clamp
verify_kernel dispatch_guard vb_runtime/src/action.rs vb_runtime/src/action/dispatch_guard.rs \
    dispatch_guard::input_fits dispatch_guard::identity dispatch_guard::another dispatch_guard::permits chain
verify_kernel value_bounds vb_core/src/value_store.rs vb_core/src/value_store/value_bounds.rs \
    value_bounds::within value_bounds::paired value_bounds::exists value_bounds::budget value_bounds::valid_cell scan
verify_kernel ticket_match vb_core/src/action.rs vb_core/src/action/ticket_match.rs \
    ticket_match::permitted ticket_match::at ticket_match::valid_key ticket_match::same refence
verify_kernel name_rules vb_core/src/action.rs vb_core/src/action/name_rules.rs \
    name_rules::bounded name_rules::nonempty names
verify_kernel branch_bounds vb_runtime/src/primitives/mod.rs vb_runtime/src/primitives/branch_bounds.rs \
    branch_bounds::valid branch_bounds::has_previous branch_bounds::append_last accumulated
verify_kernel operand_bounds vb_core/src/engine/expr_eval/mod.rs vb_core/src/engine/expr_eval/operand_bounds.rs \
    operand_bounds::fits operand_bounds::room operand_bounds::empty operand_bounds::same_key operand_bounds::top stack first
verify_kernel operand_policy vb_core/src/engine.rs vb_core/src/engine/operand_policy.rs \
    operand_policy::remaining operand_policy::numeric operand_policy::prompt operand_policy::selected choose suspend
verify_kernel lane_owner vb_runtime/src/engine/mod.rs vb_runtime/src/engine/lane_owner.rs \
    lane_owner::prefer lane_owner::owns lane_owner::active lane_owner::ordinary select
verify_kernel step_route vb_runtime/src/engine/mod.rs vb_runtime/src/engine/step_route.rs \
    step_route::contracted step_route::route_error step_route::success step_route::retry stop
verify_kernel action_secrecy vb_core/src/action.rs vb_core/src/action/action_secrecy.rs \
    action_secrecy::derive propagate
verify_kernel taint_read vb_core/src/frame.rs vb_core/src/frame/taint_read.rs \
    taint_read::classify policy
verify_kernel finite_bits vb_core/src/value.rs vb_core/src/value/finite_bits.rs \
    finite_bits::accepted magnitude prefix
verify_kernel nested_bounds vb_core/src/engine/validate.rs vb_core/src/engine/validate/nested_bounds.rs \
    nested_bounds::eligible nested_bounds::possible nested_bounds::endpoints nested_bounds::inner first
verify_kernel transport_guard vb_runtime/src/primitives/collect.rs vb_runtime/src/primitives/collect/transport_guard.rs \
    transport_guard::clear clear_suffix
verify_kernel collect_pages vb_runtime/src/primitives/collect.rs vb_runtime/src/primitives/collect/page_kernel.rs \
    page_kernel::page_end page_kernel::within page_kernel::progresses page_kernel::stable page_kernel::timely collect resume_prefix
verify_kernel budget_origin vb_runtime/src/recovery/accounting.rs vb_runtime/src/recovery/accounting/origin_kernel.rs \
    origin_kernel::after_admission origin_kernel::follow origin_kernel::record_metadata origin_kernel::complete read
verify_kernel open_boundary vb_runtime/src/shard/mod.rs vb_runtime/src/shard/boundary_kernel.rs \
    boundary_kernel::ask_is_open boundary_kernel::ask_timer_fits boundary_kernel::timer_may_fire boundary_kernel::timer_ends_run boundary_kernel::resolves_retry boundary_kernel::needs_timer settle no_question_waits_forever retry a_due_wait_is_resolved an_asked_question_can_be_answered a_retry_wait_ends_once
verify_kernel run_table vb_runtime/src/shard/mod.rs vb_runtime/src/shard/run_table.rs \
    run_table::held run_table::has_room serve closed
verify_kernel budget_cover vb_runtime/src/recovery/full/admission.rs vb_runtime/src/recovery/full/admission/budget_cover.rs \
    budget_cover::covers budget_cover::judge one_short_limit_stops recover
verify_kernel step_charge vb_runtime/src/recovery/full/frame_counters.rs vb_runtime/src/recovery/full/step_charge.rs \
    step_charge::begun step_charge::went_on step_charge::after step_charge::count step_charge::at_cut recover a_wait_counts_on_entry
verify_kernel handler_reach vb_runtime/src/recovery/full/action_failure_routing.rs vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs \
    handler_reach::wrapped handler_reach::next_stage handler_reach::adjacent handler_reach::goes_on_with recover resume \
    a_handler_can_be_cut_short moves_grow next_move in_order last_move
verify_kernel wrapped_step vb_core/src/engine/action_failure_route.rs vb_core/src/engine/action_failure_route/wrapped_step.rs \
    wrapped_step::answers_for find
verify_kernel timer_table vb_runtime/src/shard/mod.rs vb_runtime/src/shard/timer_table.rs \
    timer_table::replace_slot timer_table::move_slot \
    timer_table::comes_before timer_table::places timer_table::put timer_table::take timer_table::take_unordered compare find rank find_owner put_keeps_order set_timer remove_timer serve one_place timer_table::may_set let_in
verify_kernel succession vb_runtime/src/runtime/recovery_product/immediate_retry.rs vb_runtime/src/runtime/recovery_product/immediate_retry/succession.rs \
    succession::follows retries
verify_kernel reschedule_kernel vb_runtime/src/runtime/retry_recovery/validation.rs vb_runtime/src/runtime/retry_recovery/validation/reschedule_kernel.rs \
    reschedule_kernel::schedules reschedule_kernel::carries_on newest reschedule
verify_kernel emergency_deny vb_storage/src/journal/emergency_deny.rs vb_storage/src/journal/emergency_deny/marker.rs \
    marker::read stays off
verify_kernel artifact_numbers vb_storage/src/journal/artifact_acceptance.rs vb_storage/src/journal/artifact_acceptance/numbering.rs \
    numbering::last_issued numbering::next_number accept
verify_kernel generation_floor vb_runtime/src/shard/mod.rs vb_runtime/src/shard/generation_floor.rs \
    generation_floor::raise generation_floor::of_run generation_floor::retire generation_floor::still_counts insert step serve late_fire
verify_kernel parallel_capacity vb_core/src/frame.rs vb_core/src/frame/parallel_capacity.rs \
    parallel_capacity::within_limit parallel_capacity::enter parallel_capacity::leave serve not_negative
verify_kernel frame_size vb_ipc/src/lib.rs vb_ipc/src/frame_size.rs \
    frame_size::admitted frame_size::total frame_size::missing read_frame never_wraps permitted_commands frame_size::complete unique_cut
verify_kernel retry_rows vb_storage/src/recovery/complete_scalar.rs vb_storage/src/recovery/complete_scalar/retry_rows.rs \
    retry_rows::after retry_rows::at_end retry_rows::outcome retry_rows::outcome_at_end decided_at ends settles cut_behind_a_failure
verify_kernel run_ending vb_runtime/src/recovery/readers/ending.rs vb_runtime/src/recovery/readers/ending_kernel.rs \
    ending_kernel::first ending_kernel::newer ending_kernel::after ending_kernel::is_over over
verify_kernel sole_admission vb_runtime/src/recovery/readers/admission.rs vb_runtime/src/recovery/readers/admission_kernel.rs \
    admission_kernel::one_more admission_kernel::is_sole trusted
verify_kernel retry_decision vb_runtime/src/runtime/recovery_product/immediate_retry.rs vb_runtime/src/runtime/recovery_product/immediate_retry/decision_kernel.rs \
    decision_kernel::after decision_kernel::is_taken decided
verify_kernel pending_ticket vb_runtime/src/recovery/full/pending.rs vb_runtime/src/recovery/full/pending/held_kernel.rs \
    held_kernel::after pending
verify_kernel pending_authority vb_runtime/src/recovery/full/pending.rs \
    vb_runtime/src/recovery/full/pending/pending_authority.rs pending_authority::permits retry::valid_ticket restore
verify_kernel boundary_range vb_runtime/src/recovery/full.rs \
    vb_runtime/src/recovery/full/boundary_range.rs boundary_range::blocked_at boundary_range::blocked check
verify_kernel open_schedule vb_runtime/src/recovery/full.rs vb_runtime/src/recovery/full/schedule_kernel.rs \
    schedule_kernel::after schedule_kernel::still_counts open dropped_for_good
verify_kernel retry_timer_rows vb_runtime/src/runtime/retry_recovery.rs vb_runtime/src/runtime/retry_recovery/timer_kernel.rs \
    timer_kernel::after behind
verify_kernel handler_start vb_runtime/src/recovery/full/frame_counters.rs vb_runtime/src/recovery/full/handler_start_kernel.rs \
    handler_start_kernel::after last_moves
verify_kernel replay_pause vb_storage/src/recovery/complete_scalar/driver/image.rs vb_storage/src/recovery/complete_scalar/driver/pause.rs \
    pause::may_store one_row stored_behind
verify_kernel image_envelope vb_runtime/src/recovery/image.rs vb_runtime/src/recovery/image/envelope.rs \
    envelope::body_end first_usable reads_what_it_wrote
verify_kernel timer_fire vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/timer_fire.rs \
    timer_fire::is_due timer_fire::may_act compare serve a_due_timer_is_not_sent_back
verify_kernel failure_route vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/failure_route.rs \
    failure_route::route fail_on no_attempt_runs_twice
verify_kernel completion_fit vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/completion_fit.rs \
    completion_fit::judge store a_false_length_is_refused
verify_kernel completion_taint vb_core/src/value.rs \
    vb_core/src/value/taint.rs \
    taint::join_rank taint::join_taint taint::covers_taint taint::carries_secret covering_is_joining matches_label pass_on
verify_kernel timer_position vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs \
    vb_runtime/src/runtime/retry_recovery/validation/timer_position.rs \
    timer_position::bound unique_sequence
verify_kernel timer_policy vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs \
    vb_runtime/src/runtime/retry_recovery/validation/timer_policy.rs \
    timer_policy::permitted deadline_fits
verify_kernel adjacent_failure vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs \
    vb_runtime/src/runtime/retry_recovery/validation/adjacent_failure.rs \
    adjacent_failure::exact unique_failure
verify_kernel durable_admission vb_runtime/src/runtime/retry_recovery/validation.rs \
    vb_runtime/src/runtime/retry_recovery/validation/durable_admission.rs \
    durable_admission::agrees authority_required
verify_kernel derived_admission vb_runtime/src/runtime/retry_recovery/validation.rs \
    vb_runtime/src/runtime/retry_recovery/validation/derived_admission.rs \
    derived_admission::evidence derived_admission::accepts durable_requires_both
verify_kernel admission_owner vb_runtime/src/run_checkpoint.rs \
    vb_runtime/src/run_checkpoint/admission_owner.rs admission_owner::bind unique_run
verify_kernel image_identity vb_runtime/src/run_checkpoint.rs \
    vb_runtime/src/run_checkpoint/image_identity.rs image_identity::classify checked_dimensions
verify_kernel retry_guard vb_runtime/src/run_checkpoint.rs \
    vb_runtime/src/run_checkpoint/retry_guard.rs retry_guard::position attempt_at_pc
verify_kernel checkpoint_place vb_runtime/src/runtime/retry_recovery.rs \
    vb_runtime/src/runtime/retry_recovery/checkpoint_place.rs \
    checkpoint_place::in_its_row checkpoint_place::after_failure checkpoint_place::belongs checkpoint_place::judge serve read a_started_retry_stays_readable
verify_kernel gate_answer vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/gate_answer.rs \
    gate_answer::find gate_answer::from_future gate_answer::may_answer decide a_bound_gate_needs_a_bound_answer
verify_kernel gate_preflight vb_runtime/src/shard/lifecycle.rs \
    vb_runtime/src/shard/lifecycle/gate_preflight.rs \
    gate_preflight::remaining gate_preflight::decide admit
verify_kernel gate_pause vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/gate_pause.rs \
    gate_pause::may_open gate_pause::guards gate_pause::may_restore hold an_old_gate_guards_nothing
verify_kernel run_place vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/run_place.rs \
    run_place::is_live run_place::is_free run_place::belongs_here live route
verify_kernel move_kernel vb_runtime/src/shard/types/migration/index_plan.rs \
    vb_runtime/src/shard/types/migration/move_kernel.rs \
    move_kernel::may_begin move_kernel::moved move_kernel::is_restored move_kernel::to_give_back move_kernel::place_for move_kernel::holds_depth shift restrict a_move_has_a_place
verify_kernel prefix_order vb_runtime/src/shard/lifecycle/owned_activation/prefix.rs \
    vb_runtime/src/shard/lifecycle/owned_activation/prefix/order.rs \
    order::may_stand order::read order::record order::start order::has_origin count row parse
verify_kernel grant_route vb_runtime/src/runtime/registered_executor/gate_authority.rs \
    vb_runtime/src/runtime/registered_executor/gate_authority/grant_route.rs \
    grant_route::check_for grant_route::is_only grant_route::waits_after only dispatch waiting_call
verify_kernel run_order vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/run_order.rs \
    run_order::is_ready pick wait_in_line a_run_at_rest_is_left_alone
verify_kernel retry_rule vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/retry_rule.rs \
    retry_rule::rule_of retry_rule::allows_retry retry_rule::start retry_rule::raised retry_rule::may_wait start_retries schedule a_retry_has_a_limit
verify_kernel capacity vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/capacity.rs \
    capacity::is_usable capacity::moves_on finish_all
verify_kernel contract_table vb_runtime/src/shard/contract_validation.rs \
    vb_runtime/src/shard/contract_validation/contract_table.rs \
    contract_table::is_in_place contract_table::may_bind check_table bind
verify_kernel call_mode vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/call_mode.rs \
    call_mode::after_restart call_mode::after_settled call_mode::may_make call_mode::completion_fits serve
verify_kernel ask_reply vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/ask_reply.rs \
    ask_reply::judge ask_reply::speaks_for converse
verify_kernel completion_view vb_runtime/src/runtime/completion_observation.rs \
    vb_runtime/src/runtime/completion_observation/shown.rs \
    shown::of watch taint::join_rank taint::join_taint taint::covers_taint taint::carries_secret
verify_kernel gate_binding vb_runtime/src/shard/helpers/mod.rs \
    vb_runtime/src/shard/helpers/gate_binding.rs \
    gate_binding::first_difference serve
verify_kernel handle_missing_budget_kernel vb_runtime/src/shard/mod.rs \
    vb_runtime/src/shard/handle_missing_budget_kernel.rs \
    handle_missing_budget_kernel::handle_missing_budget \
    missing_capacity_is_allowed configured_capacity_is_rejected
verify_kernel awaiting_kernel vb_runtime/src/shard/mod.rs \
    vb_runtime/src/shard/awaiting_kernel.rs \
    awaiting_kernel::require_unfenced awaiting_kernel::prepare_awaiting_schedule \
    awaiting_kernel::record_timer_ask_boundary unfenced_accepts fenced_rejects \
    prepare_schedule_decision record_boundary
verify_kernel open_gate_for_kernel vb_runtime/src/shard/mod.rs \
    vb_runtime/src/shard/open_gate_for_kernel.rs \
    open_gate_for_kernel::open_gate_for legacy_gate_wins
check_binding source kernel "$REPO_ROOT/crates/vb_runtime/src/shard/mod.rs" \
    "$VERIFICATION_DIR/resume_helpers_kernels.rs" \
    "$REPO_ROOT/crates/vb_runtime/src/shard/validate_run_exists_kernel.rs"
verify_kernel resume_helpers_kernels vb_runtime/src/shard/mod.rs \
    vb_runtime/src/shard/has_live_suspension_kernel.rs \
    has_live_suspension_kernel::has_live_suspension validate_run_exists_kernel::validate_run_exists \
    suspension_is_present membership_is_preserved
verify_kernel expression_failure vb_core/src/engine/expression_failure.rs \
    vb_core/src/engine/expression_failure/failure_kind.rs failure_kind::ordinary_expression classify signed_bounds quotient lane
verify_kernel recovery_store vb_runtime/src/shard/lifecycle/recovery_store.rs \
    vb_runtime/src/shard/lifecycle/recovery_store_kernel.rs \
    recovery_store_kernel::decide no_checkpoint_stays_absent retry_rejects_checkpoint non_retry_checkpoint_restores
verify_kernel recovery_accounting_clock vb_runtime/src/recovery/accounting.rs \
    vb_runtime/src/recovery/accounting/recovery_accounting_clock.rs \
    recovery_accounting_clock::resolve recovery_accounting_clock::terminal origin_contract
verify_kernel recovery_arena_use vb_runtime/src/recovery/full/arena.rs \
    vb_runtime/src/recovery/full/arena/handle_bounds.rs \
    handle_bounds::requires_store handle_bounds::resolves accepted
verify_kernel recovery_charge_match vb_runtime/src/recovery/full/frame_counters.rs \
    vb_runtime/src/recovery/full/frame_counters/recovery_charge_match.rs \
    recovery_charge_match::same_charge recovery_charge_match::exits_group unique_match nested_exit
verify_kernel recovery_completed_tail vb_runtime/src/recovery/full/completed_continuation.rs \
    vb_runtime/src/recovery/full/completed_continuation/recovery_completed_tail.rs \
    recovery_completed_tail::select exact_tail
verify_kernel recovery_handler_prefix vb_runtime/src/recovery/full/action_failure_routing.rs \
    vb_runtime/src/recovery/full/action_failure_routing/recovery_handler_prefix.rs \
    recovery_handler_prefix::restorable recovery_handler_prefix::ticket_fits recovery_handler_prefix::on_route recovery_handler_prefix::precedes_ask scheduled_failure candidate
verify_kernel recovery_hydration_metadata vb_storage/src/recovery/hydrate/preconditions.rs \
    vb_storage/src/recovery/hydrate/preconditions/metadata_rules.rs \
    metadata_rules::same_run metadata_rules::after_snapshot metadata_rules::has_evidence accepts_metadata
verify_kernel recovery_hydration_refusal vb_storage/src/recovery/hydrate/classify.rs \
    vb_storage/src/recovery/hydrate/classify/recovery_hydration_refusal.rs \
    recovery_hydration_refusal::check_action recovery_hydration_refusal::check_resume action_evidence resume_evidence unsupported::RecoveryCannotResumeState::is_resumable unsupported::RecoveryCannotResumeState::priority_class
verify_kernel recovery_immediate_left vb_runtime/src/runtime/recovery_product/immediate_retry.rs \
    vb_runtime/src/runtime/recovery_product/immediate_retry/input_scope.rs \
    input_scope::immediate_left remaining_for_ticket retry::can_advance
verify_kernel recovery_input_scope vb_runtime/src/recovery/input_binding.rs \
    vb_runtime/src/recovery/input_binding/recovery_input_scope.rs \
    recovery_input_scope::bound recovery_input_scope::current recovery_input_scope::marker retained
verify_kernel recovery_optional_header vb_storage/src/recovery/complete_scalar/driver/events/admission.rs \
    vb_storage/src/recovery/complete_scalar/driver/events/admission/prefix_guard.rs \
    prefix_guard::optional prefix_guard::origin eligible prefix_guard::open
verify_kernel recovery_owned_candidate vb_runtime/src/runtime/recovery_seed/owned.rs \
    vb_runtime/src/runtime/recovery_seed/owned/recovery_owned_candidate.rs \
    recovery_owned_candidate::immediate recovery_owned_candidate::eligible extend
verify_kernel recovery_owned_eligibility vb_storage/src/recovery/replay/owned_for_each.rs \
    vb_storage/src/recovery/replay/owned_for_each/owned_eligibility.rs \
    owned_eligibility::advance owned_eligibility::needs_store owned_eligibility::selected extend retained replay
verify_kernel recovery_pause_step vb_runtime/src/recovery/full/boundary.rs \
    vb_runtime/src/recovery/full/boundary/pause_step.rs \
    pause_step::matches_step exclusive
verify_kernel recovery_pending_capacity vb_runtime/src/runtime/recovery_product/attempts.rs \
    vb_runtime/src/runtime/recovery_product/attempts/recovery_pending_capacity.rs \
    recovery_pending_capacity::permits unique_capacity slot_equivalence
verify_kernel recovery_pending_effect vb_runtime/src/recovery/full/pending/events.rs \
    vb_runtime/src/recovery/full/pending/events/pending_effect.rs \
    pending_effect::same_action pending_effect::resolves first_resolution
verify_kernel recovery_pending_layout vb_runtime/src/recovery/full/pending/validate.rs \
    vb_runtime/src/recovery/full/pending/validate/recovery_pending_layout.rs \
    recovery_pending_layout::slots recovery_pending_layout::abi restore
verify_kernel recovery_replay_step_limit vb_storage/src/recovery/complete_scalar/driver/events.rs \
    vb_storage/src/recovery/complete_scalar/driver/events/recovery_replay_step_limit.rs \
    recovery_replay_step_limit::within wait_row trace operand_policy::numeric
verify_kernel recovery_scalar_ending vb_storage/src/recovery/complete_scalar/driver.rs \
    vb_storage/src/recovery/complete_scalar/driver/scalar_ending.rs \
    scalar_ending::missing_origin scalar_ending::decide first_refusal
verify_kernel recovery_scalar_need vb_storage/src/recovery/complete_scalar.rs \
    vb_storage/src/recovery/complete_scalar/scalar_need.rs \
    scalar_need::wait_evidence scalar_need::wait_permits scalar_need::select_replay classify
verify_kernel recovery_scheduled_match vb_storage/src/recovery/types/replay.rs \
    vb_storage/src/recovery/types/replay/recovery_scheduled_match.rs \
    recovery_scheduled_match::completion recovery_scheduled_match::failure replay_checks
verify_kernel recovery_seed_shape vb_runtime/src/recovery/frame.rs \
    vb_runtime/src/recovery/frame/seed_shape.rs \
    seed_shape::dimensions seed_shape::within_caps seed_shape::in_range seed_shape::same_key seed_extents distinct_cells
verify_kernel recovery_selected_route vb_storage/src/recovery/replay/owned_for_each/supported_route.rs \
    vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs \
    selected_route::selected selected_route::retry selected_route::immediate selected_route::checkpoint retry_exists roots_need_checkpoint
verify_kernel recovery_slot_provenance vb_storage/src/recovery/hydrate_support.rs \
    vb_storage/src/recovery/hydrate_support/provenance.rs \
    provenance::resolve_slot_taint_read provenance::legacy_label legacy_write
verify_kernel recovery_summary_taint vb_storage/src/recovery/replay/summary/hydrate/taint.rs \
    vb_storage/src/recovery/replay/summary/hydrate/taint/metadata.rs \
    metadata::resolve metadata::after_write recover
verify_kernel recovery_suspension_range vb_runtime/src/recovery/full/suspended.rs \
    vb_runtime/src/recovery/full/suspended/recovery_suspension_range.rs \
    recovery_suspension_range::contains recovery_suspension_range::open_event recovery_suspension_range::timer scheduled_wait event_wait
verify_kernel recovery_timed_receipt vb_storage/src/recovery/replay/summary/hydrate/receipts/evidence.rs \
    vb_storage/src/recovery/replay/summary/hydrate/receipts/evidence/refusal.rs \
    refusal::timed refusal::answer_matches exclusive neighbors
# Every other Rust file here is a claim about production that nothing checks.
listing=$(cd "$REPO_ROOT" && find verification/verus -type f -name '*.rs' | LC_ALL=C sort)
unbound=()
while IFS= read -r file; do
    [[ " ${strong_files[*]} ${pinned[*]} " == *" $file "* ]] || unbound+=("$file")
done <<<"$listing"

if (( ${#unbound[@]} > 0 )); then
    printf 'Unbound proof: %s\n' "${unbound[@]}" >&2
    exit 1
fi
if [[ $MODE == wiring ]]; then
    echo 'Wiring only: no proof was run'
    exit 0
fi
printf '  Proofs that compile the production body: %d\n' "${#strong_files[@]}"
printf '  Of these, with every production use pinned here: %d\n' "${#pinned[@]}"
