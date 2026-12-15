#!/usr/bin/env bash
# Run from any directory with Verus and Cargo on PATH.
set -euo pipefail

cd "$(dirname -- "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-queue-verus.XXXXXXXX")
work=$(cd "$work" && pwd)
trap 'rm -rf -- "$work"' EXIT
rustc --edition 2024 -Dwarnings scripts/dst-replace.rs -o "$work/replace-once"
audit="$PWD/scripts/check-verus-production-binding.sh"
manifest="$PWD/Cargo.toml"
queue=crates/vb_storage/src/queue
group=crates/vb_storage/src/queue/writer/group
proof=verification/verus/queue_crash.rs
budget=crates/vb_core/src/budget
reservations=verification/verus/shard_reservations.rs
shard=crates/vb_runtime/src/shard
timer=verification/verus/timer_authority.rs
generation="$shard/impl_parts/chunk_001/tick_drive.rs"
pending="$shard/types/pending_timer.rs"
lifecycle="$shard/lifecycle.rs"
schedule="$shard/lifecycle/timer_resolution.rs"
restore="$shard/lifecycle/chunk_001/resume_helpers.rs"
mkdir -p "$work/$group" "$work/verification/verus" "$work/$budget"
mkdir -p "$work/$shard/impl_parts/chunk_001" "$work/$shard/types" "$work/$shard/lifecycle/chunk_001"
for file in "$timer" "$shard/mod.rs" "$shard/timer_authority.rs" "$generation" "$pending" \
    "$lifecycle" "$schedule" "$restore"; do
    cp "$file" "$work/$file"
done
cp "$budget.rs" "$work/$budget.rs"
cp "$budget/dimension.rs" "$work/$budget/dimension.rs"
cp "$reservations" "$work/$reservations"
cp "$queue/mod.rs" "$work/$queue/mod.rs"
cp "$queue/writer.rs" "$work/$queue/writer.rs"
cp "$queue/writer/flush.rs" "$work/$queue/writer/flush.rs"
cp "$group.rs" "$work/$group.rs"
cp "$group/selection.rs" "$work/$group/selection.rs"
cp "$proof" "$work/$proof"
cd "$work"

replace_once() {
    ./replace-once "$1" "$1" "$2" "$3"
}

bash "$audit" "$PWD"
echo 'Baseline passed'

# A parse error, tool failure or unrelated failing lemma cannot kill a mutant.
postcondition_mutant() {
    local module=$1 body=$2 before=$3 after=$4 name=$5
    local diagnostic=${6:-$after}
    cp "$body" original.rs
    replace_once "$body" "$before" "$after"
    if verus --no-cheating --crate-type=lib --output-json "$module" > report.json 2> failure.log; then
        echo "Survived: $name" >&2
        exit 1
    fi
    if [[ "$module" == "$timer" ]] && ! grep -Fq -- "$diagnostic" failure.log; then
        cat failure.log >&2
        echo "Expected a postcondition failure in the mutated timer function" >&2
        exit 1
    fi
    cargo run --quiet --locked --manifest-path "$manifest" \
        -p velvet-ballistics-workspace-tests --bin dst-verus -- failure "$body" < report.json
    echo "Killed: $name"
    mv original.rs "$body"
}

postcondition_mutant "$proof" "$group/selection.rs" \
    'selected > 0 && candidate > limit' 'candidate > limit' 'oversized first group rejected'
postcondition_mutant "$proof" "$proof" \
    '(73 + row % 2, row / 2)' '(73, row / 2)' 'mixed run keys alias'
postcondition_mutant "$reservations" "$budget/dimension.rs" \
    'current.checked_add(requested)' 'current.checked_sub(requested)' 'reservation subtracts'
postcondition_mutant "$reservations" "$budget/dimension.rs" \
    'current.checked_sub(requested)' 'current.checked_add(requested)' 'release adds'
postcondition_mutant "$reservations" "$budget/dimension.rs" \
    '    requested <= available' '    requested < available' 'exact capacity refused'
# Use the same two expressions as the equal-deadline Rust controls.
postcondition_mutant "$timer" "$shard/timer_authority.rs" \
    '    latest.checked_add(1)' '    latest.min(current).checked_add(1)' 'timer ignores retired generation'
postcondition_mutant "$timer" "$shard/timer_authority.rs" \
    '    current == captured' '    current >= captured' 'timer accepts older capture'
# Verus highlights the failed postcondition and the final expression, not
# necessarily the preceding checked addition that supplied its input.
postcondition_mutant "$timer" "$shard/timer_authority.rs" \
    'cursor.checked_add(offset)' 'cursor.checked_add(0)' 'timer ignores preceding events' \
    'out == (if cursor + offset < u64::MAX'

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
# A separate group module can satisfy its own imports while bypassing the verified file.
mkdir -p "$queue/writer/shadow"
cp "$group.rs" "$queue/writer/shadow/group.rs"
cp "$group/selection.rs" "$queue/writer/shadow/selection.rs"
cp "$queue/writer.rs" original.rs
replace_once "$queue/writer.rs" 'mod group;' '#[path = "writer/shadow/group.rs"] mod group;'
expect_rejected_binding 'writer redirects group module' 'queue parent module mismatch'
mv original.rs "$queue/writer.rs"

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" 'selected_flush_len(&state, self.batch_size)?' \
    'selected_flush_len(&state, usize::MAX)?'
expect_rejected_binding 'flush ignores batch limit' 'queue flush selection wiring mismatch'
mv original.rs "$queue/writer/flush.rs"

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" 'if length == 0 {' \
    'let length = length.min(1); if length == 0 {'
expect_rejected_binding 'flush shadows selected length' 'queue selected length use mismatch'
mv original.rs "$queue/writer/flush.rs"

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" 'if length == 0 {' 'if length > 0 {'
expect_rejected_binding 'flush inverts empty check' 'queue selected length use mismatch'
mv original.rs "$queue/writer/flush.rs"

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" 'commit_prepared(prepared, journal)?;' \
    '#[cfg(test)] commit_prepared(prepared, journal)?;'
expect_rejected_binding 'commit limited to tests' 'queue selected length use mismatch'
mv original.rs "$queue/writer/flush.rs"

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
cp "$generation" original.rs
replace_once "$generation" 'self.run_aggregate.retired_generation(run)' '0'
expect_rejected_binding 'timer forgets retired generation' 'timer wiring mismatch in next_pending_timer_generation'
mv original.rs "$generation"

cp "$pending" original.rs
replace_once "$pending" 'matches_generation(self.generation, generation)' 'matches_generation(generation, generation)'
expect_rejected_binding 'timer compares capture to itself' 'timer wiring mismatch in matches_authority'
mv original.rs "$pending"

# Leave the verified call in place but discard its result in each caller.
cp "$schedule" original.rs
replace_once "$schedule" 'crate::shard::timer_authority::journal_generation(cursor, offset)' \
    'let _ = crate::shard::timer_authority::journal_generation(cursor, offset); cursor.checked_add(1)'
expect_rejected_binding 'timer schedule ignores offset' 'timer wiring mismatch in scheduled_timer_generation'
mv original.rs "$schedule"

cp "$restore" original.rs
replace_once "$restore" 'let generation = crate::shard::timer_authority::journal_generation(boundary_seq.get(), 0)' \
    'let _ = crate::shard::timer_authority::journal_generation(boundary_seq.get(), 0); let generation = Some(boundary_seq.get())'
expect_rejected_binding 'timer recovery uses raw sequence' 'timer wiring mismatch in restore_recovered_timer'
mv original.rs "$restore"

cp "$lifecycle" original.rs
replace_once "$lifecycle" 'include!("lifecycle/timer_resolution.rs");' \
    '#[cfg(test)] include!("lifecycle/timer_resolution.rs");'
expect_rejected_binding 'timer schedule limited to tests' 'timer include mismatch in lifecycle/timer_resolution.rs'
mv original.rs "$lifecycle"

cp "$timer" original.rs
replace_once "$timer" 'cursor + offset == boundary,' 'false, cursor + offset == boundary,'
expect_rejected_binding 'vacuous journal timer proof' 'timer journal_rearm lemma mismatch'
mv original.rs "$timer"

cp "$timer" original.rs
cp "$shard/timer_authority.rs" verification/verus/shadow.rs
replace_once "$timer" "../../$shard/timer_authority.rs" 'shadow.rs'
verus --no-cheating --crate-type=lib "$timer"
expect_rejected_binding 'timer proof uses a private copy' 'timer proof path mismatch'
mv original.rs "$timer"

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
