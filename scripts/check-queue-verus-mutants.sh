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
budget=crates/vb_core/src/budget
reservations=verification/verus/shard_reservations.rs
mkdir -p "$work/$group" "$work/verification/verus" "$work/$budget"
cp "$budget.rs" "$work/$budget.rs"
cp "$budget/dimension.rs" "$work/$budget/dimension.rs"
cp "$reservations" "$work/$reservations"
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

# A parse error, tool failure or unrelated failing lemma cannot kill a mutant.
postcondition_mutant() {
    local module=$1 body=$2 before=$3 after=$4 name=$5
    cp "$body" original.rs
    replace_once "$body" "$before" "$after"
    if verus --no-cheating --crate-type=lib --output-json "$module" > report.json 2> failure.log; then
        echo "Survived: $name" >&2
        exit 1
    fi
    python3 - "$body" <<'PYTHON'
import json, sys
from pathlib import Path

body = sys.argv[1]
diagnostic = Path("failure.log").read_text()
lines = diagnostic.splitlines()
if not any(msg == "error: postcondition not satisfied" and
           loc.strip().startswith("--> ") and f"/{body}:" in loc
           for msg, loc in zip(lines, lines[1:])):
    raise SystemExit(diagnostic)
status = json.loads(Path("report.json").read_text())["verification-results"]
expected = 4 if body.endswith("/dimension.rs") else 5
if (status["success"] or status["encountered-vir-error"] or status["errors"] != 1
        or not status["is-verifying-entire-crate"] or status["verified"] != expected):
    raise SystemExit(f"Unexpected Verus diagnostic: {status}")
PYTHON
    echo "Killed: $name"
    mv original.rs "$body"
}

postcondition_mutant "$proof" "$group/selection.rs" \
    'selected > 0 && candidate > limit' 'candidate > limit' 'oversized first group rejected'
postcondition_mutant "$reservations" "$budget/dimension.rs" \
    'current.checked_add(requested)' 'current.checked_sub(requested)' 'reservation subtracts'
postcondition_mutant "$reservations" "$budget/dimension.rs" \
    'current.checked_sub(requested)' 'current.checked_add(requested)' 'release adds'
postcondition_mutant "$reservations" "$budget/dimension.rs" \
    '    requested <= available' '    requested < available' 'exact capacity refused'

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

# Production can bypass a verified helper without changing its proof.
cp "$budget.rs" original.rs
replace_once "$budget.rs" '!dimension::fits(requested, available)' 'requested >= available'
expect_rejected_binding 'budget bypasses comparison' 'reservation wiring mismatch'
mv original.rs "$budget.rs"

cp "$reservations" original.rs
cp "$budget/dimension.rs" verification/verus/shadow.rs
replace_once "$reservations" "../../$budget/dimension.rs" 'shadow.rs'
verus --no-cheating --crate-type=lib "$reservations"
expect_rejected_binding 'budget proof uses a private copy' 'reservation proof path mismatch'
mv original.rs "$reservations"

# A copied module still verifies, but it no longer proves the production body.
cp "$group/selection.rs" verification/verus/shadow.rs
replace_once "$proof" "../../$group/selection.rs" 'shadow.rs'
verus --no-cheating --crate-type=lib "$proof"
expect_rejected_binding 'proof bound to a private copy' 'queue proof path mismatch'
