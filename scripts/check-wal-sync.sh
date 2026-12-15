#!/usr/bin/env bash
# Optional Linux check. Observe the WAL sync request, not hardware persistence.
set -euo pipefail
if [[ $(uname -s) != Linux ]] || ! command -v strace >/dev/null; then
    echo "This check requires Linux and strace with -yy support." >&2
    exit 1
fi
cd "$(dirname "$0")/.."
work=$(mktemp -d /tmp/vb-wal-sync.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT

# Resolve the exact test executable without tracing Cargo or other tests.
cargo test --locked -p vb_storage --lib --no-run --message-format=json-render-diagnostics >"$work/build.jsonl"
binary=$(python3 - "$work/build.jsonl" <<'PY'
import json
import sys

with open(sys.argv[1]) as messages:
    paths = [obj["executable"] for obj in map(json.loads, messages)
             if obj.get("executable") and obj["target"]["name"] == "vb_storage"]
if len(paths) != 1:
    sys.exit("Expected one vb_storage test executable")
print(paths[0])
PY
)

cd "$work"
touch .vb-crash-child
status=0
VB_CRASH_GROUP=1 VB_CRASH_PHASE=89 strace -f -yy -s 1 \
    -e trace=fsync,fdatasync,write,writev -o trace "$binary" \
    --exact queue::writer::crash_dst::child_flush --ignored --nocapture || status=$?
if [[ $status != 89 ]]; then
    echo "WAL fixture exited with status $status, expected buffered cut 89" >&2
    exit 1
fi

python3 - <<'PY'
from pathlib import Path
import re
import sys

wal = Path("journal/0.jnl").resolve(strict=True)
prefix = Path("synced-prefix").read_bytes()
with wal.open("rb") as stream:
    data = stream.read(65536).rstrip(b"\0")
if not (data.startswith(prefix) and prefix.endswith(b"FJL\x03")
        and data.endswith(b"FJL\x03") and len(prefix) < len(data) < 32768):
    sys.exit("Expected one durable prefix followed by a buffered WAL batch")

# The new fixture writes sequentially into a preallocated zero-filled file.
# Counting returned bytes excludes the initial fsync during file creation.
descriptor = f"<{wal}>"
pattern = re.compile(r"\d+\s+(writev?|fsync|fdatasync)\(\d+" +
                     re.escape(descriptor) + r".*\)\s+= (\d+)")
written = 0
synced = False
with open("trace") as lines:
    for line in lines:
        if descriptor not in line:
            continue
        match = pattern.fullmatch(line.rstrip())
        if not match:
            sys.exit(f"Failed or incomplete WAL syscall: {line}")
        operation, result = match.groups()
        if operation in ("write", "writev"):
            written += int(result)
        elif written > len(prefix):
            sys.exit("The buffered batch was synced unexpectedly")
        elif operation == "fsync" and result == "0" and written == len(prefix):
            synced = True
if written != len(data) or not synced:
    sys.exit(f"Expected successful fsync at byte {len(prefix)} before the buffered "
             f"batch, observed {written}/{len(data)} WAL bytes, synced={synced}")
print(f"WAL fsync confirmed after {len(prefix)} bytes, before {written - len(prefix)} buffered bytes")
PY
