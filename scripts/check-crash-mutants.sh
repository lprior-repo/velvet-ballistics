#!/usr/bin/env bash
set -euo pipefail

if [[ $# -gt 1 || ($# == 1 && $1 != --wal-sync) ]]; then
    echo "Usage: $0 [--wal-sync]" >&2
    exit 2
fi
cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-crash-mutants.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
rustc --edition 2024 -Dwarnings scripts/dst-replace.rs -o "$work/replace-once"
cp -RL crates fuzz Cargo.toml Cargo.lock rust-toolchain.toml "$work/"
mkdir "$work/scripts"
cp scripts/check-wal-sync.sh scripts/dst-wal.rs "$work/scripts/"
cd "$work"
export CARGO_TARGET_DIR="$work/target" CARGO_BUILD_BUILD_DIR="$work/target"
test_name=queue::writer::crash_dst::durable_prefix_recovers_at_every_boundary

run_crash_test() {
    cargo test --locked -p vb_storage --lib "$test_name" \
        -- --exact --format pretty --color never --test-threads=2 > "$1.log" 2>&1
}

if ! run_crash_test baseline ||
    ! grep -Fxq "test $test_name ... ok" baseline.log ||
    ! grep -Fq 'test result: ok. 1 passed; 0 failed;' baseline.log; then
    cat baseline.log >&2
    exit 1
fi
echo "Baseline passed: $test_name"

group=crates/vb_storage/src/queue/writer/group.rs
cp "$group" group.original

check_group_mutant() {
    local mutant=$1 before=$2 after=$3 diagnostic=$4
    ./replace-once group.original "$group" "$before" "$after"

    if run_crash_test "$mutant"; then
        echo "Survived: $mutant" >&2
        exit 1
    fi
    # Child exit alone is insufficient. Require the specific failed schedule.
    if ! grep -Fxq "test $test_name ... FAILED" "$mutant.log" ||
        ! grep -Fq 'test result: FAILED. 0 passed; 1 failed;' "$mutant.log" ||
        ! grep -Fq "$diagnostic" "$mutant.log"; then
        cat "$mutant.log" >&2
        exit 1
    fi
    echo "Killed: $mutant"
}

check_group_mutant split_group \
    'let span = queued_event_span(item)?;' 'let span = queued_event_span(item)?.min(1);' \
    'crash schedule group=0 phase=86 split retry group 1..3 limit=1'
check_group_mutant overflush \
    'Selection::Stop => break,' 'Selection::Stop => return Ok(state.pending.len()),' \
    'crash schedule group=0 phase=86 split retry group 0..1 limit=2'
cp group.original "$group"

if [[ ${1:-} == --wal-sync ]]; then
    scripts/check-wal-sync.sh
    site=crates/vb_storage/src/disk.rs
    cp "$site" site.original
    for call in 'durability(Some(PersistMode::' 'persist(PersistMode::'; do
        ./replace-once site.original "$site" "${call}SyncAll" "${call}Buffer"
        status=0
        scripts/check-wal-sync.sh >buffer.log 2>&1 || status=$?
        if [[ $status != 1 ]] || ! awk '
            /^Expected successful fsync at byte [1-9][0-9]* before the buffered batch, observed [1-9][0-9]*\/[1-9][0-9]* WAL bytes, synced=False$/ {
                split($12, bytes, "/")
                if (bytes[1] == bytes[2] && $6 < bytes[1]) matched++
            }
            END {exit matched != 1}
        ' buffer.log; then
            cat buffer.log >&2
            echo 'Expected a missing fsync with all bytes written' >&2
            exit 1
        fi
        echo "Killed: buffer_without_sync ${call%%(*}"
    done
    cp site.original "$site"
fi

# Exercise the production queue through the private DST binary. The only
# change between builds is refusal of an identical, already durable event.
build_dst() {
    cargo build --locked --quiet -p velvet-ballistics-workspace-tests --bin dst
}

dst="$CARGO_TARGET_DIR/debug/dst"
build_dst
"$dst" example storage > full.trace
printf '%s\n' 'storage-v1 runs73+74-groups121 empty' submit ack drop restart submit ack > expected.trace
for trace in full expected; do
    "$dst" replay storage < "$trace.trace"
done
echo 'Baseline passed: storage replay'

stage=crates/vb_storage/src/queue/writer/stage.rs
./replace-once "$stage" "$stage" 'if existing == *event {
            return Ok(());
        }' 'drop(existing);'
build_dst

require_duplicate_refusal() {
    local trace=$1 status=0
    local refusal='Failure \{[^{}]*operation: Ack, [^{}]*actual: DuplicateRefusal\(74, 0\) \}'
    "$dst" replay storage < "$trace.trace" > "$trace.out" 2> "$trace.err" || status=$?
    # Match the first failure itself. Step counts change during reduction.
    if [[ $status != 1 ]] ||
        ! grep -Eo "$refusal" "$trace.out" > "$trace.failure"; then
        cat "$trace.out" "$trace.err" >&2
        echo "Expected DuplicateRefusal(74, 0) on Ack during $trace replay" >&2
        exit 1
    fi
}

require_duplicate_refusal full
"$dst" minimize storage < full.trace > reduced.trace
diff -u expected.trace reduced.trace
require_duplicate_refusal reduced
diff -u full.failure reduced.failure
echo 'Killed: reject_identical_redelivery'
