#!/usr/bin/env bash
# VB_DST_SEED and VB_DST_CASES select runtime schedules. Storage is exhaustive.
set -euo pipefail
cd "$(dirname -- "$0")/.."
revision=$(git rev-parse --verify HEAD 2>/dev/null || printf 'unavailable')
if [ "$revision" != unavailable ] && ! git diff --quiet HEAD -- crates scripts/check-dst.sh Cargo.toml Cargo.lock; then
    revision="$revision-dirty"
fi
printf 'DST revision=%s seed=%s runtime_cases=%s workflow_cases=%s\n' \
    "$revision" "${VB_DST_SEED-0}" "${VB_DST_CASES-128}" "${VB_DST_WORKFLOW_CASES-8}"
log=$(mktemp)
trap 'rm -f -- "$log"' EXIT
cargo test --locked -p vb_core --test aggregate_usage_dimensions -- --format pretty --color never --test-threads=2 | tee "$log"
# The dimension matrix has 23 budget fields, run count and global quota.
# Also reject an ignored case outside the individually named sentinels.
if ! grep -Fq 'test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;' "$log"; then
    echo 'Expected all 25 aggregate usage cases to run' >&2
    exit 1
fi
cargo test --locked -p vb_runtime --test action_queue_dst --test timer_wheel_dst --test aggregate_admission_dst \
    -- --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p vb_runtime --lib migrated_submission_checks_destination_capacity \
    -- --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p vb_storage --test stale_batch -- --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p vb_storage --lib poisoned_writer_stops_both_flush_modes_before_staging_or_retirement \
    -- --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p vb_storage --lib _dst -- --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p vb_storage --lib queue::writer::crash_dst::replay_survives_second_crash \
    -- --ignored --exact --format pretty --color never --test-threads=2 | tee -a "$log"

cargo test --locked -p vb_storage --lib queue::writer::crash_dst::torn_tail::every_buffered_tail_prefix_recovers_whole_groups \
    -- --ignored --exact --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p velvet-ballistics-workspace-tests --test vopr_deterministic_runtime_sim \
    --test retry_tracker_differential --test vopr_deterministic_storage_sim --test runtime_strict_resume_crash_prefix \
    -- --format pretty --color never --test-threads=2 | tee -a "$log"

# A disconnected module or renamed test can silently leave only RNG checks.
for test_name in \
    stale_batch_rejects_lowest_conflict_without_partial_writes \
    queue::writer::queue_failure_tests::poisoned_writer_stops_both_flush_modes_before_staging_or_retirement \
    queue::writer::queue_bytes_tests::grouped_flush_dst_preserves_prefix_and_exact_byte_reservations \
    queue::writer::crash_dst::durable_prefix_recovers_at_every_boundary \
    queue::writer::crash_dst::replay_survives_second_crash \
    queue::writer::crash_dst::torn_tail::every_buffered_tail_prefix_recovers_whole_groups \
    schedule_guard_rejects_individual_completion_changes \
    separate_runs_cannot_spend_each_others_retry \
    completion_taint_is_part_of_duplicate_identity \
    exhausted_retry_cannot_reopen_the_failed_ticket \
    retry_masks_preserve_independent_authority \
    fencing::vopr_fencing_token_epoch_attempt_simulation \
    lattice::vopr_cancel_kill_lattice_monotonicity_simulation \
    slot_taint::vopr_slot_cell_and_join_taint_monotonicity_simulation \
    vopr_multi_run_crash_recovery_durability_across_256_seeds \
    vopr_codec_bitflip_and_torn_tail_fault_injection_across_300_seeds \
    vopr_disk_corrupt_record_fail_closed_across_24_seeds \
    vopr_isolated_fresh_db_recovery_equivalence_across_16_seeds \
    durable_completion_and_interrupted_resume_recover_without_reissuing_action \
    durable_completion_before_continuation_recovers_without_reissuing_action \
    scripted_resume_refusals_preserve_retry_authority \
    seeded_strict_workflow_replay_matches_uninterrupted \
    runtime::tests::scenarios::migrated_submission_checks_destination_capacity \
    cold_recovery::cold_recovery_refusals_preserve_ticket_and_release_budget \
    shard_reservations::recovery_matrix::recover_every_projected_pending_action \
    shard_reservations::replay_projected_reservation_matrix \
    incident_limit_refuses_overcommit_and_shrink_until_release \
    max_incident_emissions \
    max_active_runs \
    global_quota_cost_units \
    seeded_aggregate_admission_history \
    refused_admission_header_never_publishes_submission \
    rejected_submission_releases_only_its_own_charge \
    seeded_queue_and_warning_schedules \
    virtual_time_matches_insertion_order_log \
    recovery::tests::retry_replay_dst::retry_replay_dst_preserves_authority_until_matching_schedule \
    queue::writer::retry_journal_dst::committed_duplicate_matrix_survives_faults_and_reopen
do
    if ! grep -Fxq "test $test_name ... ok" "$log"; then
        printf 'Missing passing simulation %s\n' "$test_name" >&2
        exit 1
    fi
done
