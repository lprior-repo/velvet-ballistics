#!/usr/bin/env bash
# cargo-mutants skips the include! containing the queue implementation.
set -euo pipefail

cd "$(dirname "$0")/.."
work=$(mktemp -d /tmp/vb-queue-mutants.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
cp -RL crates fuzz Cargo.toml Cargo.lock rust-toolchain.toml "$work/"
cd "$work"
export CARGO_TARGET_DIR="$work/target" VB_DST_SEED=0 VB_DST_CASES=1
target=action_queue_dst
test_name=seeded_queue_and_warning_schedules
source_file=crates/vb_runtime/src/action_queue/queue.rs
cp "$source_file" original.rs

run_queue_test() {
    cargo test --locked -p vb_runtime --test "$target" "$test_name" \
        -- --exact --format pretty --color never > "$1.log" 2>&1
}

baseline() {
    if ! run_queue_test baseline ||
        ! grep -Fxq "test $test_name ... ok" baseline.log ||
        ! grep -Fq 'test result: ok. 1 passed; 0 failed;' baseline.log; then
        cat baseline.log >&2
        exit 1
    fi
    echo "Baseline passed: $test_name"
}
baseline

check_mutant() {
    local name=$1 before=$2 after=$3 trace=$4 cause=${5:-}
    # Count exact strings, including repeats on the same line. Never stack mutations.
    python3 - "$name" "$before" "$after" "$source_file" <<'PYTHON'
from pathlib import Path
import sys

name, before, after, target = sys.argv[1:]
original = Path("original.rs").read_bytes()
needle = before.encode()
count = original.count(needle)
if count != 1:
    raise SystemExit(f"Expected one mutation site for {name}, found {count}")
Path(target).write_bytes(original.replace(needle, after.encode(), 1))
PYTHON
    if run_queue_test "$name"; then
        echo "Survived: $name" >&2
        exit 1
    fi
    # Compilation failures, unrelated panics and empty test selections are errors.
    if ! grep -Fxq "test $test_name ... FAILED" "$name.log" ||
        ! grep -Fq 'test result: FAILED. 0 passed; 1 failed;' "$name.log" ||
        ! grep -F "$signature$trace" "$name.log" | grep -Fq -- "$cause"; then
        cat "$name.log" >&2
        exit 1
    fi
    echo "Killed: $name at $trace"
}

signature='assertion `left == right` failed: '
check_mutant threshold 'depth >= threshold' 'depth > threshold' '(0, 1, 1, Submit)'
check_mutant fifo 'pop_front()' 'pop_back()' '(0, 2, 4, Complete)'
check_mutant capacity 'inner.items.len() >=' 'inner.items.len() >' '(0, 1, 2, Submit)'
check_mutant warning_full 'BackpressureWarningOutcome::ChannelFull' 'BackpressureWarningOutcome::NotSent' '(0, 1, 4, Submit)'
check_mutant disconnected 'BackpressureWarningOutcome::ChannelDisconnected' 'BackpressureWarningOutcome::NotSent' '(0, 1, 529, Submit)'
check_mutant rounding 'checked_add(scaled, 9)' 'checked_add(scaled, 0)' '(0, 2, 1, Submit)'

# The same temporary build also checks that shard admission is reversible.
cp original.rs "$source_file"
source_file=crates/vb_runtime/src/shard/impl_parts/chunk_001/resource_ledger.rs
cp "$source_file" original.rs
target=aggregate_admission_dst
test_name=seeded_aggregate_admission_history
signature='seed=0 Err("step='
baseline
check_mutant overcommit 'next.fits_within(capacity)' 'self.ledger.active_usage.fits_within(capacity)' '4 Toggle' 'expected Err(ResourceQuotaExceeded'
check_mutant lost_charge 'self.ledger.active_usage = next;
        Ok(())
    }

    pub(crate) fn reserve_admission_quota' 'let _discard = next;
        Ok(())
    }

    pub(crate) fn reserve_admission_quota' '1 Toggle' 'expected AggregateResourceUsage'
check_mutant stale_owner 'self.ledger.reservations.swap_remove(&run)' 'self.ledger.reservations.get(&run)' '5 Toggle' 'expected None, got Some(AggregateReservation'
