#!/usr/bin/env bash
# VB_DST_SEED and VB_DST_CASES select runtime schedules. Storage is exhaustive.
set -euo pipefail
cd "$(dirname -- "$0")/.."
log=$(mktemp)
trap 'rm -f -- "$log"' EXIT
cargo test --locked -p vb_runtime --test action_queue_dst --test timer_wheel_dst \
    -- --format pretty --color never --test-threads=2 | tee "$log"
cargo test --locked -p vb_storage --lib _dst -- --format pretty --color never --test-threads=2 | tee -a "$log"
cargo test --locked -p vb_storage --lib queue::writer::crash_dst::replay_survives_second_crash \
    -- --ignored --exact --format pretty --color never --test-threads=2 | tee -a "$log"

# A disconnected module or renamed test can silently leave only RNG checks.
for test_name in \
    queue::writer::crash_dst::durable_prefix_recovers_at_every_boundary \
    queue::writer::crash_dst::replay_survives_second_crash \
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
