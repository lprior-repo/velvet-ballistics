#!/usr/bin/env bash
# Check journal group boundaries across process death and optional WAL sync.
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

group=crates/vb_storage/src/queue/writer/group.rs
cp "$group" group.original

check_group_mutant() {
    local mutant=$1 before=$2 after=$3 diagnostic=$4
    python3 - "$group" "$before" "$after" <<'PYTHON'
from pathlib import Path
import sys

source, before, after = sys.argv[1:]
original = Path("group.original").read_bytes()
if original.count(before.encode()) != 1:
    raise SystemExit(f"Expected one queue mutation site for {before}")
Path(source).write_bytes(original.replace(before.encode(), after.encode()))
PYTHON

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

if [[ ${1:-} == --wal-sync ]]; then
    cp group.original "$group"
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
