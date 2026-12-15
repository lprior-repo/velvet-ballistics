#!/usr/bin/env bash
# Check that splitting an atomic journal group is observable across process death.
set -euo pipefail

if [[ $# -gt 1 || ($# == 1 && $1 != --wal-sync) ]]; then
    echo "Usage: $0 [--wal-sync]" >&2
    exit 2
fi
cd "$(dirname "$0")/.."
work=$(mktemp -d /tmp/vb-crash-mutants.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
# Storage unit tests include the master document at compile time.
cp -RL crates fuzz Cargo.toml Cargo.lock rust-toolchain.toml velvet-ballistics-MASTER.md "$work/"
mkdir "$work/scripts"
cp scripts/check-wal-sync.sh "$work/scripts/"
cd "$work"
export CARGO_TARGET_DIR="$work/target"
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

cp crates/vb_storage/src/queue/writer/group.rs group.original
python3 - <<'PYTHON'
from pathlib import Path

source = Path("crates/vb_storage/src/queue/writer/group.rs")
original = source.read_bytes()
needle = b"let span = queued_event_span(item)?;"
if original.count(needle) != 1:
    raise SystemExit("Expected one queue span mutation site")
source.write_bytes(original.replace(needle, b"let span = queued_event_span(item)?.min(1);"))
PYTHON

if run_crash_test split_group; then
    echo "Survived: split_group" >&2
    exit 1
fi
# Child exit alone is insufficient. Require the parent to report a failed schedule.
if ! grep -Fxq "test $test_name ... FAILED" split_group.log ||
    ! grep -Fq 'test result: FAILED. 0 passed; 1 failed;' split_group.log ||
    ! grep -Fq 'crash schedule group=0 phase=86 split retry group 1..3' split_group.log; then
    cat split_group.log >&2
    exit 1
fi
echo "Killed: split_group"

if [[ ${1:-} == --wal-sync ]]; then
    cp group.original crates/vb_storage/src/queue/writer/group.rs
    scripts/check-wal-sync.sh
    python3 - <<'PYTHON'
from pathlib import Path

source = Path("crates/vb_storage/src/queue/writer/flush.rs")
original = source.read_bytes()
needle = b"Some(fjall::PersistMode::SyncAll)"
if original.count(needle) != 1:
    raise SystemExit("Expected one WAL sync mutation site")
source.write_bytes(original.replace(needle, b"Some(fjall::PersistMode::Buffer)"))
PYTHON
    status=0
    scripts/check-wal-sync.sh >buffer.log 2>&1 || status=$?
    if [[ $status != 1 ]] || ! grep -Eq '^Expected successful fsync at byte [1-9][0-9]* before the buffered batch, observed ([1-9][0-9]*)/\1 WAL bytes, synced=False$' buffer.log; then
        cat buffer.log >&2
        echo 'Expected a missing fsync with all bytes written' >&2
        exit 1
    fi
    echo 'Killed: buffer_without_sync'
fi
