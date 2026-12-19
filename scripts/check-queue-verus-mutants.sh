#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname -- "$0")/.."
source scripts/verus-env.sh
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
frame=crates/vb_core/src/frame
marks=verification/verus/frame_marks.rs
state_machine="$frame/parts/impl_004_state_machines.rs"
generation="$shard/impl_parts/chunk_001/tick_drive.rs"
pending="$shard/types/pending_timer.rs"
lifecycle="$shard/lifecycle.rs"
stop="$shard/lifecycle/terminal.rs"
control="$shard/lifecycle/chunk_002_run_control.rs"
batch="$shard/lifecycle/chunk_004.rs"
lattice=verification/verus/cancel_kill_lattice.rs
runtime=verification/verus/ipc_runtime_transitions.rs
event="$shard/types/runtime_state.rs"
action=crates/vb_core/src/action
retry=verification/verus/retry_attempt.rs
identity=verification/verus/ipc_strict_admission.rs
recovery=verification/verus/unsupported_recovery_state.rs
storage=crates/vb_storage/src
unsupported="$storage/recovery/types/unsupported.rs"
retry_id=verification/verus/retry_identity.rs
kernel="$storage/recovery/retry_identity_kernel.rs"
ipc=crates/vb_ipc/src
payload=verification/verus/ipc_capacity_bounds.rs
step_budget=verification/verus/step_budget.rs
taint=verification/verus/taint_lattice.rs
core=crates/vb_core/src
admission=crates/vb_runtime/src/recovery/full/admission
refinement=crates/vb_runtime/src/ipc_refinement.rs
preflight="$shard/lifecycle/chunk_003_chunks/chunk_002_failure_preflight.rs"
product=crates/vb_runtime/src/runtime/recovery_product
schedule="$shard/lifecycle/timer_resolution.rs"
restore="$shard/lifecycle/chunk_001/resume_helpers.rs"
mkdir -p "$work/$group" "$work/verification/verus" "$work/$budget"
mkdir -p "$work/$frame/parts"
for file in "$ipc/lib.rs" "$ipc/bounded.rs" "$ipc/bounded/limits.rs" "$payload" \
    "$identity" "$admission.rs" "$admission/identity.rs" "$refinement" "${admission%/*}.rs" \
    "$recovery" "$storage/lib.rs" "$storage/recovery/mod.rs" "$storage/recovery/types/mod.rs" "$unsupported" \
    "$retry_id" "$kernel" "$storage/recovery/retry_authority.rs" "$storage/recovery/types/replay.rs" \
    verification/verus/step_state_machine.rs "$core/engine/step.rs" "$core/engine/signals/outcome.rs" \
    "$step_budget" "$core/engine.rs" "$core/engine/signals.rs" "$core/engine/signals/budget.rs" \
    "$taint" "$core/lib.rs" "$core/value.rs" "$core/value/taint.rs" \
    "$retry" "$action.rs" "$action/retry.rs" "$preflight" "$shard/lifecycle/chunk_003.rs" \
    "$shard/helpers/mod.rs" "$shard/helpers/retry.rs" "$product.rs" "$product/immediate_retry.rs"; do
    mkdir -p "$work/$(dirname "$file")"
    cp "$file" "$work/$file"
done
for file in "$frame.rs" "$frame/transition.rs" "$frame/handled_failure_rearm.rs" "$frame/rearm_bounds.rs" "$state_machine" "$marks"; do
    cp "$file" "$work/$file"
done
mkdir -p "$work/$shard/impl_parts/chunk_001" "$work/$shard/types" "$work/$shard/lifecycle/chunk_001"
for file in "$timer" "$shard/mod.rs" "$shard/timer_authority.rs" "$generation" "$pending" \
    "$lifecycle" "$schedule" "$restore" "$stop" "$control" "$batch" "$lattice" \
    "$runtime" "$event" "$shard/types.rs" "$shard/transitions.rs"; do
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

unbound=verification/verus/unbound.rs
printf 'use vstd::prelude::*;\nverus! {\npub(crate) proof fn orphan(n: nat) ensures n + 1 > n {}\n}\n' > "$unbound"
verus --no-cheating --crate-type=lib "$unbound"
if bash "$audit" "$PWD" >audit.log 2>&1 || ! grep -Fxq "Unbound proof: $unbound" audit.log; then
    cat audit.log >&2
    exit 1
fi
echo 'Killed: unbound restricted proof'
mkdir -p verification/verus/production_inner
mv "$unbound" "verification/verus/production_inner/unbound.rs"
if bash "$audit" "$PWD" >audit.log 2>&1 || ! grep -Fxq 'Unbound proof: verification/verus/production_inner/unbound.rs' audit.log; then
    cat audit.log >&2
    exit 1
fi
echo 'Killed: unbound proof under production_inner'
rm verification/verus/production_inner/unbound.rs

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

postcondition_mutant "$payload" "$ipc/bounded/limits.rs" 'actual > limit' 'actual >= limit' 'payload rejects exact fit'
postcondition_mutant verification/verus/step_state_machine.rs "$core/engine/signals/outcome.rs" \
    'EngineSignal::AwaitingAsk => Some(StepState::Asking)' 'EngineSignal::AwaitingAsk => Some(StepState::Waiting)' 'ask mapped to wait'
postcondition_mutant "$step_budget" "$core/engine/signals/budget.rs" \
    'remaining.saturating_sub(1)' 'remaining.saturating_sub(2)' 'step budget double charge'
postcondition_mutant "$retry_id" "$kernel" \
    '&& offered.capacity == scheduled.capacity' '&& offered.capacity >= scheduled.capacity' 'retry accepts extra capacity'
postcondition_mutant "$recovery" "$unsupported" \
    '&& !self.pending_timers' '&& self.pending_timers' 'recovery accepts pending timer'
postcondition_mutant "$taint" "$core/value/taint.rs" \
    'if a_disc >= b_disc' 'if a_disc <= b_disc' 'taint join downgrades operands'
postcondition_mutant "$identity" "$admission/identity.rs" \
    'else if !source || !workflow' 'else if !source && !workflow' 'identity accepts a single mismatched workflow'
postcondition_mutant "$retry" "$action/retry.rs" \
    'recorded.max(ticket).checked_add(1)' 'ticket.checked_add(1)' 'retry ignores recorded attempt'
postcondition_mutant "$runtime" "$event" \
    'Self::Resume => Some(RuntimeState::Resuming)' 'Self::Resume => Some(RuntimeState::Running)' 'resume skips Resuming'
postcondition_mutant "$lattice" "$stop" \
    '=> Batch::Pair(abandoned, terminal)' '=> Batch::Pair(terminal, abandoned)' 'terminal row precedes abandonment'
postcondition_mutant "$lattice" "$stop" \
    'if live {' 'if live || retained {' 'terminal run wins twice'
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
postcondition_mutant "$timer" "$shard/timer_authority.rs" \
    '    latest.checked_add(1)' '    latest.min(current).checked_add(1)' 'timer ignores retired generation'
postcondition_mutant "$timer" "$shard/timer_authority.rs" \
    '    current == captured' '    current >= captured' 'timer accepts older capture'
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

cp "$ipc/bounded.rs" original.rs
replace_once "$ipc/bounded.rs" 'limits::check(payload.len(), max.get())' 'limits::check(payload.len(), usize::MAX)'
expect_rejected_binding 'payload bypasses configured limit' 'payload limit wiring mismatch'
mv original.rs "$ipc/bounded.rs"

cp "$core/engine/step.rs" original.rs
replace_once "$core/engine/step.rs" 'run.write_step_state(pc, state)?;' 'run.mark_succeeded(pc)?;'
expect_rejected_binding 'signal mark bypass' 'signal mark wiring mismatch'
mv original.rs "$core/engine/step.rs"
cp "$core/engine/signals.rs" original.rs
replace_once "$core/engine/signals.rs" 'budget::take(&mut self.remaining, MAX_STEP_BUDGET)' 'budget::take(&mut self.remaining, u64::MAX)'
expect_rejected_binding 'step budget limit bypass' 'step budget wiring mismatch'
mv original.rs "$core/engine/signals.rs"
cp "$frame/handled_failure_rearm.rs" original.rs
replace_once "$frame/handled_failure_rearm.rs" 'let mut current = failed;' 'return Ok(()); let mut current = failed;'
expect_rejected_binding 'rearm accepts before inspecting handler' 'frame rearm guard wiring mismatch'
mv original.rs "$frame/handled_failure_rearm.rs"

cp "$storage/recovery/retry_authority.rs" original.rs
replace_once "$storage/recovery/retry_authority.rs" 'identity(&old.ticket, old.input, old.output)' 'identity(&old.ticket, input, output)'
expect_rejected_binding 'retry compares offered slots to themselves' 'retry identity wiring mismatch'
mv original.rs "$storage/recovery/retry_authority.rs"

cp "$core/value.rs" original.rs
replace_once "$core/value.rs" 'mod taint;' '#[path = "shadow.rs"] mod taint;'
expect_rejected_binding 'production redirects taint' 'taint proof binding mismatch'
mv original.rs "$core/value.rs"

cp "$recovery" original.rs
cp "$unsupported" verification/verus/copied_recovery.rs
replace_once "$recovery" "../../$unsupported" 'copied_recovery.rs'
verus --no-cheating --crate-type=lib "$recovery"
expect_rejected_binding 'recovery proof uses private copy' 'recovery proof binding mismatch'
mv original.rs "$recovery"
rm verification/verus/copied_recovery.rs

cp "$admission.rs" original.rs
replace_once "$admission.rs" 'binding.policy_matches,' 'binding.run_id_matches,'
expect_rejected_binding 'recovery substitutes run for policy' 'admission identity wiring mismatch'
mv original.rs "$admission.rs"

cp "$preflight" original.rs
replace_once "$preflight" 'next_attempt(current, ticket.attempt' 'next_attempt(0, ticket.attempt'
expect_rejected_binding 'live retry discards current attempt' 'retry wiring mismatch in preflight_retry_outcome'
mv original.rs "$preflight"

cp "$product/immediate_retry.rs" original.rs
replace_once "$product/immediate_retry.rs" 'retry::can_advance(' 'retry::valid_ticket('
expect_rejected_binding 'recovery authorizes exhausted attempt' 'retry wiring mismatch in remaining_immediate_retry'
mv original.rs "$product/immediate_retry.rs"

cp "$shard/transitions.rs" original.rs
replace_once "$shard/transitions.rs" 'match event.target()' 'match RuntimeEvent::Submit.target()'
expect_rejected_binding 'adapter ignores runtime event' 'runtime event target wiring mismatch'
mv original.rs "$shard/transitions.rs"

cp "$shard/transitions.rs" original.rs
replace_once "$shard/transitions.rs" 'record_applied(run, event);' 'record_applied(run, RuntimeEvent::Resume);'
expect_rejected_binding 'observer substitutes runtime event' 'runtime event target wiring mismatch'
mv original.rs "$shard/transitions.rs"

cp "$batch" original.rs
replace_once "$batch" '[first, last]' '[last, first]'
expect_rejected_binding 'adapter reverses terminal batch' 'terminal batch wiring mismatch'
mv original.rs "$batch"

cp "$control" original.rs
replace_once "$control" 'terminal::decide(live, !live' 'terminal::decide(true, !live'
expect_rejected_binding 'adapter bypasses live ownership' 'terminal decision wiring mismatch'
mv original.rs "$control"

cp "$control" original.rs
replace_once "$control" 'let attempt = self' 'return Ok(()); let attempt = self'
expect_rejected_binding 'terminal commit returns before writing' 'terminal decision wiring mismatch'
mv original.rs "$control"

cp "$batch" original.rs
replace_once "$batch" 'RuntimeJournalEvent::RunKilled { run, attempt }' \
    'RuntimeJournalEvent::RunCancelled { run, reason: None, attempt }'
expect_rejected_binding 'kill journals cancellation' 'terminal reservation or event mismatch'
mv original.rs "$batch"

cp "$state_machine" original.rs
replace_once "$state_machine" 'if transition::mark(current, state)' 'if transition::mark(current, StepState::Running)'
expect_rejected_binding 'frame ignores requested state' 'frame mark wiring mismatch'
mv original.rs "$state_machine"

cp "$marks" original.rs
cp "$frame/transition.rs" verification/verus/copied.rs
replace_once "$marks" "../../$frame/transition.rs" 'copied.rs'
verus --no-cheating --crate-type=lib "$marks"
expect_rejected_binding 'frame proof uses private copy' 'frame proof path mismatch'
mv original.rs "$marks"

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
replace_once "$queue/writer/flush.rs" 'let _write_guard = journal
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;' 'let _write_guard = ();'
expect_rejected_binding 'writer skips journal serialization' 'queue selected length use mismatch'
mv original.rs "$queue/writer/flush.rs"

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" 'self.max_event_payload_bytes,' 'u32::MAX,'
expect_rejected_binding 'writer bypasses event limit' 'queue selected length use mismatch'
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

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" \
    '        #[cfg(test)]
        super::crash_dst::before_commit();
        commit_prepared(prepared, journal)?;
        #[cfg(test)]
        super::crash_dst::after_commit();
        Ok(retire_committed(&mut state, length, pending_bytes))' \
    '        let report = retire_committed(&mut state, length, pending_bytes);
        #[cfg(test)]
        super::crash_dst::before_commit();
        commit_prepared(prepared, journal)?;
        #[cfg(test)]
        super::crash_dst::after_commit();
        Ok(report)'
expect_rejected_binding 'writer retires before durable commit' 'queue commit/retirement ordering mismatch'
mv original.rs "$queue/writer/flush.rs"

cp "$queue/writer/flush.rs" original.rs
replace_once "$queue/writer/flush.rs" \
    '        #[cfg(test)]
        super::crash_dst::before_commit();
        commit_prepared(prepared, journal)?;
        #[cfg(test)]
        super::crash_dst::after_commit();' \
    '        #[cfg(test)]
        super::crash_dst::after_commit();
        commit_prepared(prepared, journal)?;
        #[cfg(test)]
        super::crash_dst::before_commit();'
expect_rejected_binding 'writer swaps crash cuts' 'queue crash cut ordering mismatch'
mv original.rs "$queue/writer/flush.rs"

writer_mutant() {
    cp "$group.rs" original.rs
    replace_once "$group.rs" "$1" "$2"
    expect_rejected_binding "$3" "$4"
    mv original.rs "$group.rs"
}

writer_mutant 'pub(super) fn selected_flush_len(' '#[cfg(test)] pub(super) fn selected_flush_len(' \
    'selector limited to tests' 'queue selection wiring mismatch'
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

cp "$generation" original.rs
replace_once "$generation" 'self.run_aggregate.retired_generation(run)' '0'
expect_rejected_binding 'timer forgets retired generation' 'timer wiring mismatch in next_pending_timer_generation'
mv original.rs "$generation"

cp "$pending" original.rs
replace_once "$pending" 'matches_generation(self.generation, generation)' 'matches_generation(generation, generation)'
expect_rejected_binding 'timer compares capture to itself' 'timer wiring mismatch in matches_authority'
mv original.rs "$pending"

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

decoy_module() {
    local wrapper=$1 kernel=$2 module=$3 label=$4 path_attr
    path_attr="#[path = \"../../$kernel\"]"
    cp "$wrapper" original.rs
    cp "$kernel" "verification/verus/$module.rs"
    replace_once "$wrapper" "$path_attr" "const _: &str = r#\"$path_attr mod $module;\"#;"
    verus --no-cheating --crate-type=lib "$wrapper"
    expect_rejected_binding "$label path appears only in a string" "$label proof path mismatch"
    mv original.rs "$wrapper"
    rm "verification/verus/$module.rs"
}

decoy_module "$payload" "$ipc/bounded/limits.rs" limits payload
decoy_module "$proof" "$group/selection.rs" selection queue
decoy_module "$reservations" "$budget/dimension.rs" dimension reservation
decoy_module "$timer" "$shard/timer_authority.rs" authority timer

cp "$reservations" original.rs
cp "$budget/dimension.rs" verification/verus/shadow.rs
replace_once "$reservations" "../../$budget/dimension.rs" 'shadow.rs'
verus --no-cheating --crate-type=lib "$reservations"
expect_rejected_binding 'budget proof uses a private copy' 'reservation proof path mismatch'
mv original.rs "$reservations"

cp "$group/selection.rs" verification/verus/shadow.rs
replace_once "$proof" "../../$group/selection.rs" 'shadow.rs'
verus --no-cheating --crate-type=lib "$proof"
expect_rejected_binding 'proof bound to a private copy' 'queue proof path mismatch'
