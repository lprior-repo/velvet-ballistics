#!/usr/bin/env bash
# Run from any directory with Verus and Python 3 on PATH.
set -euo pipefail

cd "$(dirname -- "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-queue-verus.XXXXXXXX")
work=$(cd "$work" && pwd)
trap 'rm -rf -- "$work"' EXIT
audit="$PWD/scripts/check-verus-production-binding.sh"
group=crates/vb_storage/src/queue/writer/group
proof=verification/verus/queue_crash.rs
mkdir -p "$work/$group" "$work/verification/verus"
cp "$group.rs" "$work/$group.rs"
cp "$group/selection.rs" "$work/$group/selection.rs"
cp "$proof" "$work/$proof"
cd "$work"

replace_once() {
    python3 - "$@" <<'PYTHON'
from pathlib import Path
import sys

path, before, after = sys.argv[1:]
source = Path(path).read_bytes()
if source.count(before.encode()) != 1:
    raise SystemExit(f"Expected a single occurrence of {before!r} in {path}")
Path(path).write_bytes(source.replace(before.encode(), after.encode(), 1))
PYTHON
}

bash "$audit" "$PWD"
echo 'Baseline passed'

# Stop even when the very first atomic group exceeds the requested batch size.
cp "$group/selection.rs" original.rs
replace_once "$group/selection.rs" 'selected > 0 && candidate > limit' 'candidate > limit'
if verus --no-cheating --crate-type=lib --output-json "$proof" > report.json 2> failure.log; then
    echo 'Survived: oversized first group rejected' >&2
    exit 1
fi
# A parse error, tool failure or unrelated failing lemma cannot kill this mutant.
if ! grep -Fq 'postcondition not satisfied' failure.log ||
    ! grep -Fq '/group/selection.rs:' failure.log; then
    cat failure.log >&2
    exit 1
fi
python3 - <<'PYTHON'
import json
from pathlib import Path

status = json.loads(Path("report.json").read_text())["verification-results"]
if (status["success"] or status["encountered-vir-error"] or status["errors"] != 1
        or not status["is-verifying-entire-crate"]):
    raise SystemExit(f"Unexpected Verus diagnostic: {status}")
PYTHON
echo 'Killed: oversized first group rejected'
mv original.rs "$group/selection.rs"

expect_rejected_binding() {
    if bash "$audit" "$PWD" > audit.log 2>&1; then
        echo "Survived: $1" >&2
        exit 1
    fi
    if ! grep -Fxq "ERROR: $2" audit.log; then
        cat audit.log >&2
        exit 1
    fi
    echo "Killed: $1"
}

# Change only the production writer. Each probe must fail for the intended reason.
writer_mutant() {
    cp "$group.rs" original.rs
    replace_once "$group.rs" "$1" "$2"
    expect_rejected_binding "$3" "$4"
    mv original.rs "$group.rs"
}

writer_mutant 'match select_group(selected, span, state.pending.len(), batch_size)' \
    'match Selection::Advance(span)' 'writer bypasses selection' 'queue selection wiring mismatch'
writer_mutant 'let span = queued_event_span(item)?;' \
    'let span = queued_event_span(item)?.min(1);' 'split span' 'queue selection wiring mismatch'
writer_mutant 'selected = candidate,' 'selected = candidate.min(batch_size),' \
    'clamped Advance' 'queue selection wiring mismatch'
cp "$group/selection.rs" "$(dirname "$group")/shadow.rs"
writer_mutant 'mod selection;' '#[path = "shadow.rs"] mod selection;' \
    'writer uses a private copy' 'queue writer path override'
writer_mutant 'use self::selection::{Selection, select_group};' \
    'use self::selection::Selection;' 'missing selector import' 'queue selection import mismatch'

# A copied module still verifies, but it no longer proves the production body.
cp "$group/selection.rs" verification/verus/shadow.rs
replace_once "$proof" "../../$group/selection.rs" 'shadow.rs'
verus --no-cheating --crate-type=lib "$proof"
expect_rejected_binding 'proof bound to a private copy' 'queue proof path mismatch'
