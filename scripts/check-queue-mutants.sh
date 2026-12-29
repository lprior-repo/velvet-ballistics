#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-queue-mutants.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
rustc --edition 2024 -Dwarnings scripts/dst-replace.rs -o "$work/replace-once"
cp -RL crates fuzz Cargo.toml Cargo.lock rust-toolchain.toml "$work/"
cd "$work"
export CARGO_TARGET_DIR="$work/target" CARGO_BUILD_BUILD_DIR="$work/target"
export VB_DST_SEED=0 VB_DST_CASES=1
source_file=

run_selected_test() {
    cargo test --locked "${target[@]}" "$test_name" \
        -- --exact --format pretty --color never > "$1.log" 2>&1
}

baseline() {
    if [[ -n $source_file ]]; then
        cp original.rs "$source_file"
    fi
    source_file=$1
    test_name=$2
    signature=$3
    shift 3
    target=("$@")
    cp "$source_file" original.rs
    if ! run_selected_test baseline ||
        ! grep -Fxq "test $test_name ... ok" baseline.log ||
        ! grep -Fq 'test result: ok. 1 passed; 0 failed;' baseline.log; then
        cat baseline.log >&2
        exit 1
    fi
    echo "Baseline passed: $test_name"
}

check_mutant() {
    local name=$1 before=$2 after=$3 trace=$4 cause=${5:-}
    ./replace-once original.rs "$source_file" "$before" "$after"
    if run_selected_test "$name"; then
        echo "Survived: $name" >&2
        exit 1
    fi
    if ! grep -Fxq "test $test_name ... FAILED" "$name.log" ||
        ! grep -Fq 'test result: FAILED. 0 passed; 1 failed;' "$name.log" ||
        ! grep -F "$signature$trace" "$name.log" | grep -Fq -- "$cause"; then
        cat "$name.log" >&2
        exit 1
    fi
    echo "Killed: $name at $trace"
}

# cargo-mutants skips the include! containing the queue implementation.
baseline crates/vb_runtime/src/action_queue/depth.rs \
    seeded_queue_and_warning_schedules 'assertion `left == right` failed: ' \
    -p vb_runtime --test action_queue_dst
check_mutant capacity '    used >=' '    used >' '(0, 1, 2, Submit)'

baseline crates/vb_runtime/src/action_queue/queue.rs \
    seeded_queue_and_warning_schedules 'assertion `left == right` failed: ' \
    -p vb_runtime --test action_queue_dst
check_mutant threshold 'depth >= threshold' 'depth > threshold' '(0, 1, 1, Submit)'
check_mutant fifo 'pop_front()' 'pop_back()' '(0, 2, 4, Complete)'
check_mutant warning_full 'BackpressureWarningOutcome::ChannelFull' 'BackpressureWarningOutcome::NotSent' '(0, 1, 4, Submit)'
check_mutant disconnected 'BackpressureWarningOutcome::ChannelDisconnected' 'BackpressureWarningOutcome::NotSent' '(0, 1, 529, Submit)'
check_mutant rounding 'checked_add(scaled, 9)' 'checked_add(scaled, 0)' '(0, 2, 1, Submit)'

baseline crates/vb_runtime/src/shard/impl_parts/chunk_001/resource_ledger.rs \
    seeded_aggregate_admission_history 'seed=0 Err("step=' \
    -p vb_runtime --test aggregate_admission_dst
check_mutant overcommit 'next.fits_within(capacity)' 'self.ledger.active_usage.fits_within(capacity)' '4 Toggle' 'expected Err(ResourceQuotaExceeded'
check_mutant lost_charge 'self.ledger.active_usage = next;
        Ok(())
    }

    pub(crate) fn reserve_admission_quota' 'let _discard = next;
        Ok(())
    }

    pub(crate) fn reserve_admission_quota' '1 Toggle' 'expected AggregateResourceUsage'
check_mutant stale_owner 'self.ledger.reservations.swap_remove(&run)' 'self.ledger.reservations.get(&run)' '5 Toggle' 'expected None, got Some(AggregateReservation'

baseline crates/vb_ipc/src/server/reactor.rs \
    server::reactor::deadline_dst::fragmented_clients_obey_exact_idle_deadlines '' \
    -p vb_ipc --lib
check_mutant late_idle_eviction \
    'now.saturating_duration_since(client.last_activity) >= self.idle_timeout' \
    'now.saturating_duration_since(client.last_activity) > self.idle_timeout' \
    'idle peer must expire at equality'

baseline crates/vb_runtime/src/shard/lifecycle/retry_delay_recovery.rs \
    runtime::tests::scenarios::retry_dst::retry_recovery_obeys_both_clocks '' \
    -p vb_runtime --lib
check_mutant early_retry_recovery \
    '            timer.deadline_unix_ms,' \
    '            timer.deadline_unix_ms.saturating_sub(1),' \
    'recovered retry due instant differs'

baseline crates/vb_runtime/src/shard/timer_authority.rs \
    runtime::tests::scenarios::repeated_timer_dst::repeated_timer_dst_rejects_duplicate_fire '' \
    -p vb_runtime --lib
check_mutant stale_timer_dispatch \
    '    current == captured' '    current >= captured' \
    'duplicate first fire must not resolve the second wait, queued=true'
check_mutant reset_timer_generation \
    '    latest.checked_add(1)' '    latest.min(current).checked_add(1)' \
    'duplicate first fire must not resolve the second wait, queued=false'

baseline crates/vb_storage/src/recovery/complete_scalar.rs \
    runtime::tests::scenarios::repeated_timer_dst::strict_restart_matrix::strict_restart_matrix_legal_boundaries_recover_exactly '' \
    -p vb_runtime --lib
check_mutant skip_scalar_wait \
    'K::WaitUntil { .. } => waits = true,' 'K::WaitUntil { .. } => waits = false,' \
    'boundary skipped scalar replay'

baseline crates/vb_runtime/src/engine/types/evidence.rs \
    engine::drive::tests::scalar_drive::scalar_drive_replays_tlc_edges 'scalar replay got BuildList|BuildList|' \
    -p vb_runtime --lib
check_mutant success_before_output \
    'self.events
            .push(EvidenceEvent::StepSucceeded { step, output });' \
    'self.events
            .push(EvidenceEvent::StepSucceeded { step, output });
        let end = self.events.len();
        if end >= 2 && matches!(self.events.get(end - 2), Some(EvidenceEvent::SlotWritten { .. })) {
            self.events.swap(end - 2, end - 1);
        }' \
    '1|1|0|StepBudgetExhausted|SP-|11;22;L0;-|S;C;S;-|B0,Y0:2,W2=L0@S|L[11@S,22@C]' \
    'expected BuildList|BuildList|1|1|0|StepBudgetExhausted|SP-|11;22;L0;-|S;C;S;-|B0,W2=L0@S,Y0:2|L[11@S,22@C]'

baseline crates/vb_http/src/transport/body.rs \
    transport::body_model::http_body_replays_tlc_completions 'HTTP adapter skipped a read: ' \
    -p vb_http --lib
check_mutant skip_body_probe \
    'let completion = reader.read(destination);' \
    'if body.bytes.len() == limit {
            return Ok(body.bytes);
        }
        let completion = reader.read(destination);' \
    '4|0|4|Chunk|3|Read|3'
