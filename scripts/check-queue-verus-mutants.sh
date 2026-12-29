#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname -- "$0")/.."
source scripts/verus-env.sh
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-queue-verus.XXXXXXXX")
work=$(cd "$work" && pwd)
trap 'rm -rf -- "$work"' EXIT
rustc --edition 2024 -Dwarnings scripts/dst-replace.rs -o "$work/replace-once"
audit="$PWD/scripts/check-verus-production-binding.sh"
source scripts/build-dst-verus.sh
build_dst_verus "$PWD/Cargo.toml" "$work"
DST_VERUS="$work/dst-verus" bash scripts/check-ask-reply-callers.sh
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
mkdir -p "$work/verification"
cp -R crates "$work/crates"
cp -R verification/verus "$work/verification/verus"
cd "$work"

gate() {
    "$work/dst-verus" "$@"
}

# A separate shell preserves errexit even when a caller expects failure.
audit_binding() {
    bash -c 'binding_checker=$1; audit=$2; shift 2; source "$audit" "$@"' \
        vb-mutation-audit "$work/dst-verus" "$audit" "$@"
}

replace_once() {
    ./replace-once "$1" "$1" "$2" "$3"
}

record_verified_pairs=1 audit_binding "$PWD" 3>verified-pairs.tsv
declare -A verified_bodies=()
while IFS=$'\t' read -r pins body; do
    verified_bodies["$pins"]=$body
done <verified-pairs.tsv
[[ ${#verified_bodies[@]} == 0 ]] && exit 1
echo 'Baseline passed'

unbound=verification/verus/unbound.rs
printf 'use vstd::prelude::*;\nverus! {\npub(crate) proof fn orphan(n: nat) ensures n + 1 > n {}\n}\n' > "$unbound"
verus --no-cheating --crate-type=lib "$unbound"
if audit_binding "$PWD" wiring >audit.log 2>&1 || ! grep -Fxq "Unbound proof: $unbound" audit.log; then
    cat audit.log >&2
    exit 1
fi
echo 'Killed: unbound restricted proof'
mkdir -p verification/verus/production_inner
mv "$unbound" "verification/verus/production_inner/unbound.rs"
if audit_binding "$PWD" wiring >audit.log 2>&1 || ! grep -Fxq 'Unbound proof: verification/verus/production_inner/unbound.rs' audit.log; then
    cat audit.log >&2
    exit 1
fi
echo 'Killed: unbound proof under production_inner'
rm verification/verus/production_inner/unbound.rs

postcondition_mutant() {
    local module=$1 body=$2 before=$3 after=$4 name=$5
    local diagnostic=${6:-$after} whole
    cp "$body" original.rs
    whole=$(gate proofs < <(verus --no-cheating --crate-type=lib --output-json "$module" 2>/dev/null))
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
    gate failure "$body" "$whole" < report.json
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
postcondition_mutant "$retry_id" "$kernel" \
    '&& offered.fence > scheduled.fence
        && offered.input' '&& offered.fence >= scheduled.fence
        && offered.input' 'retry accepts a reused fence'
postcondition_mutant verification/verus/budget_finalize.rs "$core/budget/retry_envelope.rs" \
    'u64::from(retries) + 1' 'u64::from(retries)' 'budget omits the initial attempt'
postcondition_mutant "$recovery" "$unsupported" \
    '&& !self.pending_timers' '&& self.pending_timers' 'recovery accepts pending timer'
postcondition_mutant "$recovery" "$unsupported" \
    'slot_taint: self.slot_taint || other.slot_taint,' 'slot_taint: self.slot_taint,' 'union drops right taint'
postcondition_mutant "$recovery" "$unsupported" \
    '        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions' \
    '        !self.slot_values && !self.slot_taint && !self.action_payloads' 'support ignores pending actions'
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

kernel_mutant() {
    local module="verification/verus/$1.rs" body="crates/$2"
    postcondition_mutant "$module" "$body" "$3" "$4" "$1: $5"
}

postcondition_mutant verification/verus/awaiting_kernel.rs "$shard/awaiting_kernel.rs" \
    '    !fenced' '    fenced' 'awaiting_unfenced: fenced input accepted'
postcondition_mutant verification/verus/awaiting_kernel.rs "$shard/awaiting_kernel.rs" \
    'deadline: register_timer,' 'deadline: !register_timer,' 'awaiting_schedule: timer deadline inverted'
postcondition_mutant verification/verus/awaiting_kernel.rs "$shard/awaiting_kernel.rs" \
    '    sequence.is_some()' '    sequence.is_none()' 'awaiting_boundary: present boundary omitted'
postcondition_mutant verification/verus/handle_missing_budget_kernel.rs "$shard/handle_missing_budget_kernel.rs" \
    '    !has_capacity' '    has_capacity' 'missing_budget: configured capacity accepted'
postcondition_mutant verification/verus/open_gate_for_kernel.rs "$shard/open_gate_for_kernel.rs" \
    '        Some(id) => Some(id),' '        Some(_id) => bound,' 'open_gate: legacy gate ignored'
postcondition_mutant verification/verus/resume_helpers_kernels.rs "$shard/has_live_suspension_kernel.rs" \
    '    timer_armed || ask_armed' '    timer_armed && ask_armed' 'live_suspension: single suspension ignored'
postcondition_mutant verification/verus/resume_helpers_kernels.rs "$shard/validate_run_exists_kernel.rs" \
    '    run_present' '    !run_present' 'validate_run: present run rejected'
postcondition_mutant verification/verus/recovery_store.rs "$shard/lifecycle/recovery_store_kernel.rs" \
    $'    if !has_checkpoint {\n        RestoreDecision::NoCheckpoint' $'    if has_checkpoint {\n        RestoreDecision::NoCheckpoint' 'recovery_restore: missing checkpoint restored'

# One wrong production body for each proof with a kernel of its own.
kernel_mutant encoding_policy vb_http/src/transport/encoding_policy.rs 'token[7] == upper[7]' 'token[7] == upper[6]' 'bad final coding byte accepted'
kernel_mutant projection_policy vb_http/src/projection_policy.rs '    value >= 0' '    value > 0' 'drop zero workflow count'
kernel_mutant poll_policy vb_ipc/src/server/poll_policy.rs '    if ready {' '    if ready && !deferred {' 'retry delays ready work'
kernel_mutant poll_policy vb_ipc/src/server/poll_policy.rs '    next < current' '    next > current' 'latest client deadline wins'
kernel_mutant limit_policy vb_http/src/limit_policy.rs '    bytes <= cap' '    bytes < cap' 'full-size header rejected'
kernel_mutant limit_policy vb_http/src/limit_policy.rs '    elapsed <= budget' '    elapsed < budget' 'reject deadline equality'
kernel_mutant frame_size vb_ipc/src/frame_size.rs '    actual == declared' '    actual >= declared' 'trailing payload accepted'
kernel_mutant submission_identity vb_ipc/src/server/handlers/submission_identity.rs 'while i < resolved.len()' 'while i < 31' 'last digest byte ignored'
kernel_mutant submit_policy vb_ipc/src/server/handlers/submit_policy.rs 'Kind::Named, None | Some(Kind::Named)' 'Kind::Named, None | Some(Kind::Inline)' 'cross-wired named submission'
kernel_mutant answer_ticket vb_ipc/src/server/answer_ticket.rs 'ticket.saturating_sub(65_536)' 'ticket.saturating_sub(65_535)' 'slot offset shifted'
kernel_mutant frame_size vb_ipc/src/frame_size.rs '    payload <= limit' '    payload < limit' 'exact command payload rejected'
kernel_mutant projection_policy vb_http/src/projection_policy.rs 'if status != 200 {' 'if status >= 400 {' 'permit redirects'
kernel_mutant limit_policy vb_http/src/limit_policy.rs 'value != 0 && value <= cap' 'value <= cap' 'zero-size configuration accepted'
kernel_mutant origin_policy vb_http/src/transport/origin_policy.rs 'same_authority && same_scheme' 'same_authority || same_scheme' 'one matching component suffices'
kernel_mutant flag_policy vb_ipc/src/flag_policy.rs \
    'raw & reserved != 0 {' 'raw & reserved == 0 {' 'reserved bits bypass refusal'
kernel_mutant queue_room vb_storage/src/queue/writer/pending_room.rs \
    'Some(bytes) => bytes.checked_add(row),' 'Some(bytes) => Some(bytes.saturating_add(row)),' 'a saturated charge hides overflow'
kernel_mutant status_byte vb_storage/src/status_byte.rs \
    '        _ => Header::Unknown(byte),' '        _ => Header::Finished,' 'unknown header becomes terminal'
kernel_mutant status_byte vb_storage/src/status_byte.rs \
    '    !custom || byte >= first_custom' '    !custom || byte > first_custom' 'reject first legal custom byte'
kernel_mutant key_guard vb_storage/src/keys/key_guard.rs \
    '    run != 0' '    run > 1' 'run one is no longer usable'
kernel_mutant retained_identity vb_storage/src/inputs/retained_identity.rs \
    'owner != run || !artifact || matches!' 'owner != run || matches!' 'ignore artifact in recovery'
kernel_mutant retained_identity vb_storage/src/inputs/retained_identity.rs \
    'matches!(mode, Read::Direct(false))' 'matches!(mode, Read::Recovery)' 'reject recovery and waive source'
kernel_mutant digest_binding vb_storage/src/digest_binding.rs \
    '    computed && declared && evidence' '    computed && declared' 'unverified artifact digest'
kernel_mutant digest_binding vb_storage/src/digest_binding.rs \
    '    complete && source && declared' '    complete && declared' 'unrelated source matches'
kernel_mutant digest_binding vb_storage/src/digest_binding.rs \
    '    held < incoming' '    held <= incoming' 'replace equal sequence'
kernel_mutant index_identity vb_storage/src/index_identity.rs \
    '    owner == run' '    owner >= run' 'accept later owners'
kernel_mutant index_identity vb_storage/src/index_identity.rs \
    '    actual == expected' '    actual >= expected' 'accept larger fields'
kernel_mutant workflow_progress vb_core/src/workflow/forward_edges/progress.rs "    target > source" "    target >= source" "self edge passes"
kernel_mutant workflow_intervals vb_core/src/workflow/loop_regions/interval.rs "    b < c || d < a" "    b <= c || d < a" "touching intervals are disjoint"
kernel_mutant workflow_intervals vb_core/src/workflow/loop_regions/interval.rs "    lo <= step && step <= hi" "    lo <= step && step < hi" "exclude control"
kernel_mutant workflow_limits vb_core/src/workflow/compile_limits.rs '    used <= limit' '    used < limit' 'reject_full_count'
kernel_mutant workflow_limits vb_core/src/workflow/compile_limits.rs '    amount <= cap' '    amount >= cap' 'inverted_cap'
kernel_mutant workflow_limits vb_core/src/workflow/compile_limits.rs '    budget != 0' '    budget == 0' 'empty_budget'
kernel_mutant workflow_bundle vb_core/src/root_bundle/bundle_limits.rs '    saved != 0 && saved == declared' '    saved == declared' 'zero_bundle'
kernel_mutant workflow_bundle vb_core/src/root_bundle/bundle_limits.rs 'if workflow < hard' 'if workflow > hard' 'larger_blob_limit'
kernel_mutant workflow_bundle vb_core/src/root_bundle/bundle_limits.rs '    used <= ceiling' '    used < ceiling' 'full_bundle'
kernel_mutant workflow_lanes vb_core/src/workflow/lane_order.rs '    owner < step && step < join' '    owner <= step && step < join' 'owner_as_entry'
kernel_mutant workflow_lanes vb_core/src/workflow/lane_order.rs 'if candidate > entry && candidate < bound' 'if candidate >= entry && candidate < bound' 'self_boundary'
kernel_mutant workflow_lanes vb_core/src/workflow/lane_order.rs '    entry <= target && target < bound' '    entry <= target && target <= bound' 'sibling_jump'
kernel_mutant workflow_input_bounds vb_core/src/workflow/input_bounds.rs '    lower <= value && value <= upper' '    lower < value && value <= upper' 'exclude_lower'
kernel_mutant workflow_input_bounds vb_core/src/workflow/input_bounds.rs '    upper < lower' '    upper <= lower' 'empty_singleton'
kernel_mutant workflow_input_bounds vb_core/src/workflow/input_bounds.rs '    length < 0' '    length <= 0' 'negative_zero'
kernel_mutant workflow_facts vb_core/src/workflow/slot_flow/fact_policy.rs '    !(checking && absent)' '    !checking' 'reject_present'
kernel_mutant workflow_facts vb_core/src/workflow/slot_flow/fact_policy.rs '    !checking || kinds & !allowed & !dynamic == 0' '    !checking || kinds & !allowed == 0' 'reject_dynamic'
kernel_mutant workflow_facts vb_core/src/workflow/slot_flow/fact_policy.rs '    prior != 0 && prior != next' '    prior != next' 'reject_first_write'
kernel_mutant workflow_lifecycle vb_core/src/workflow/lifecycle_policy.rs '(LifecycleState::Active, LifecycleCommand::Cancel)' '(LifecycleState::Active, LifecycleCommand::Cancel | LifecycleCommand::Resume)' 'resume an already active run'
kernel_mutant workflow_lifecycle vb_core/src/workflow/lifecycle_policy.rs '(LifecycleState::Failed, LifecycleCommand::Retry)' '(LifecycleState::Completed, LifecycleCommand::Retry)' 'retry after completion'
kernel_mutant workflow_peaks vb_core/src/workflow/peak_policy.rs 'if items < lanes' 'if items > lanes' 'oversubscribe'
kernel_mutant workflow_peaks vb_core/src/workflow/peak_policy.rs 'if child > prior' 'if child < prior' 'lose_peak'
kernel_mutant workflow_peaks vb_core/src/workflow/peak_policy.rs '    seen == nested' '    seen != nested' 'invert_parent'
kernel_mutant workflow_loops vb_core/src/workflow/loop_policy.rs '    slot && body && done && lo < check' '    slot && body && done && lo <= check' 'body_as_check'
kernel_mutant workflow_loops vb_core/src/workflow/loop_policy.rs '    kind && start && body' '    kind && start' 'enter_middle'
kernel_mutant workflow_loops vb_core/src/workflow/loop_policy.rs '    done || finish || (error && later)' '    done || finish || error' 'backward_error'
kernel_mutant workflow_loops vb_core/src/workflow/loop_policy.rs '    !(inside && handler)' '    !inside' 'reject_internal'
kernel_mutant workflow_profile vb_core/src/workflow/profile_policy.rs '    if start || lane_end || join' '    if start || lane_end' 'ignore join'
kernel_mutant workflow_profile vb_core/src/workflow/profile_policy.rs '    !matches!(profile, WorkflowIrProfile::LegacyV2)' '    matches!(profile, WorkflowIrProfile::LegacyV2)' 'swap analysis'
kernel_mutant workflow_source vb_core/src/workflow/source_policy.rs '    count <= capacity' '    count < capacity' 'full_symbols'
kernel_mutant workflow_source vb_core/src/workflow/source_policy.rs '    declared == measured' '    declared >= measured' 'allow_extra_symbols'
kernel_mutant workflow_source vb_core/src/workflow/source_policy.rs '    previous < alias' '    previous <= alias' 'duplicate_alias'
kernel_mutant workflow_targets vb_core/src/workflow/target_policy.rs '    index < count' '    index <= count' 'one_past_target'
kernel_mutant workflow_targets vb_core/src/workflow/target_policy.rs '    branches != 0 || fallback' '    branches != 0 && fallback' 'reject_fallback'
kernel_mutant workflow_targets vb_core/src/workflow/target_policy.rs '    body != done' '    body == done' 'alias_targets'
kernel_mutant workflow_visit vb_core/src/root_bundle/graph/visit_policy.rs '    } else if active {' '    } else if !active {' 'descend into active child'
kernel_mutant workflow_scope vb_core/src/workflow/scope_policy.rs '    owner == expected_owner && entry == expected_entry' '    owner == expected_owner' 'miss_entry'
kernel_mutant workflow_scope vb_core/src/workflow/scope_policy.rs '    expected == owner' '    expected != owner' 'wrong_owner'
kernel_mutant workflow_scope vb_core/src/workflow/scope_policy.rs '    right_join && root && seen' '    right_join && root' 'missing_root'
kernel_mutant workflow_scope vb_core/src/workflow/scope_policy.rs '    !(first_success && !observed)' '    !first_success' 'ignore_success'
kernel_mutant workflow_schema vb_core/src/workflow/schema_policy.rs '    !required || inline || cold' '    !required || inline' 'forget cold default'
kernel_mutant workflow_schema vb_core/src/workflow/schema_policy.rs '    !inline || !cold' '    !inline && !cold' 'reject single default'
kernel_mutant workflow_schema vb_core/src/workflow/schema_policy.rs '    !present || supported' '    !present && supported' 'reject valid keyword'
kernel_mutant workflow_secrets vb_core/src/workflow/secret_policy.rs '        expected && secret' '        expected' 'accept public root'
kernel_mutant workflow_secrets vb_core/src/workflow/secret_policy.rs '    !output && !error' '    !output' 'ignore error writes'
kernel_mutant workflow_pair vb_core/src/workflow/pair_policy.rs '    !output && !retry && !direct_next' '    !output && !direct_next' 'permit retry'
kernel_mutant workflow_pair vb_core/src/workflow/pair_policy.rs '    right_owner && right_join' '    right_owner' 'ignore join id'
kernel_mutant workflow_stack vb_core/src/workflow/stack_policy.rs 'if high < depth' 'if high > depth' 'lose_stack_peak'
kernel_mutant workflow_stack vb_core/src/workflow/stack_policy.rs '    required == declared' '    required <= declared' 'padded_stack'
kernel_mutant workflow_bundle vb_core/src/root_bundle/bundle_limits.rs '    position < boundary' '    position <= boundary' 'past_arena'
kernel_mutant workflow_peaks vb_core/src/workflow/peak_policy.rs '    acc.checked_add(extra)' '    acc.checked_sub(extra)' 'subtract_lane'
kernel_mutant workflow_scope vb_core/src/workflow/scope_policy.rs 'target <= origin' 'target < origin' 'unregistered_self_edge'
kernel_mutant workflow_secrets vb_core/src/workflow/secret_policy.rs 'destination && !identity' 'destination || !identity' 'identity_copy'
kernel_mutant workflow_secrets vb_core/src/workflow/secret_policy.rs '!identity && (destination || source)' '!identity && destination' 'lost_source'
kernel_mutant workflow_loops vb_core/src/workflow/loop_policy.rs 'body == target && lo <= body && end <= hi' 'body == target && lo <= body' 'escaping_backedge'
kernel_mutant budget_bounds vb_core/src/budget/budget_bounds.rs \
    'used != 0 && within(used, cap)' 'within(used, cap)' 'allows zero'
kernel_mutant delivery_settlement vb_runtime/src/shard/delivery.rs \
    'refusal && before == after {' 'refusal {' 'a torn refusal is dropped'
kernel_mutant graph_domain vb_core/src/budget/graph_domain.rs \
    '    entry < count' '    entry <= count' 'accept end index'
kernel_mutant lane_bounds vb_core/src/budget/concurrent/lane_bounds.rs \
    '!(lane && (empty || hits_join))' '!(lane && empty)' 'ordinary jump skips lane end'
kernel_mutant loop_width vb_core/src/budget/concurrent/loop_width.rs \
    'if count < slots' 'if count > slots' 'oversubscribe children'
kernel_mutant gate_identity vb_core/src/manual_gate/gate_identity.rs \
    'attempt && !(artifact_zero || policy_zero || input_zero)' 'attempt && !(artifact_zero || policy_zero)' 'ignore input digest'
kernel_mutant gate_identity vb_core/src/manual_gate/gate_identity.rs \
    'bytes == trimmed && text(' 'bytes >= trimmed && text(' 'padded identity admitted'
kernel_mutant receipt_shape vb_core/src/manual_gate/receipt_shape.rs \
    'required == present && (!present || valid)' 'required == present' 'invalid field accepted'
kernel_mutant gate_replay vb_runtime/src/manual_gate/gate_replay.rs \
    '    matches || escalation' '    matches && escalation' 'timeout needs a delegate'
kernel_mutant participants vb_runtime/src/manual_gate/participants.rs \
    '    } else if !approver {' '    } else if approver {' 'deny valid actor'
kernel_mutant receipt_check vb_runtime/src/manual_gate/receipt_check.rs \
    '    gate && run && approval' '    gate && approval' 'ignore run'
kernel_mutant admission_route vb_runtime/src/admission/admission_route.rs \
    '    if durable {' '    if !durable {' 'durability inverted'
kernel_mutant policy_layer vb_runtime/src/policy/policy_layer.rs \
    '    if emergency {' '    if emergency && !matching {' 'rule bypasses emergency'
kernel_mutant submission_tag vb_storage/src/admission/submission_tag.rs \
    '    !strict || accepted' '    !strict && accepted' 'refuse strict current version'
kernel_mutant evidence_check vb_storage/src/admission/verification/evidence_check.rs \
    '    source && policy && ir && proof && capabilities' '    source && policy && ir && capabilities' 'skip proof'
kernel_mutant record_binding vb_core/src/manual_gate/record_binding.rs \
    '    paired(record, binding) && risk' '    paired(record, binding) || risk' 'policy overrides wrong binding'
kernel_mutant choice_peak vb_core/src/budget/concurrent/choice_peak.rs \
    'if first >= next' 'if first < next' 'take smaller branch'
kernel_mutant listener_policy vb_ipc/src/server/listener_policy.rs \
    'AcceptOutcome::Failed => AcceptStep::Later' 'AcceptOutcome::Failed => AcceptStep::Stop' 'no free descriptor stops the listener'
kernel_mutant startup_policy velvet_ballistics/src/ipc_serve/startup_policy.rs \
    'RunOutcome::NoPlace if can_wait =>' 'RunOutcome::NoPlace =>' 'the waiting line has no end'
kernel_mutant parallel_ledger vb_runtime/src/recovery/full/parallel_ledger.rs \
    'current.checked_sub(count)' 'Some(current.saturating_sub(count))' 'a history that closes too much passes'
kernel_mutant recovery_authorization vb_runtime/src/manual_gate/recovery_authorization.rs \
    'GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {' \
    'GateDecision::Delegate => AuthorizationKind::Approve, GateDecision::Deny | GateDecision::RequestMoreEvidence => {' \
    'delegation incorrectly uses approval authorization'
kernel_mutant recovery_authorization vb_runtime/src/manual_gate/recovery_authorization.rs \
    'kind: recovery_authorization_kind(decision),' 'kind: input.kind,' 'trust provisional authorization kind'
kernel_mutant gate_authorization vb_core/src/manual_gate/authorization.rs \
    '    high_risk || separation_distinct
}' '    high_risk
}' 'the separation flag is ignored'
kernel_mutant gate_authorization vb_core/src/manual_gate/authorization.rs \
    'Err(AuthorizationRefusal::BreakGlassNotAllowed)
    } else if !input.has_justification' 'Err(AuthorizationRefusal::WrongRole)
    } else if !input.has_justification' 'a refusal gives the wrong reason'
kernel_mutant lane_rearm vb_core/src/engine/signals/lane_rearm.rs \
    'StepState::Failed => LaneRearm::Refuse' 'StepState::Failed => LaneRearm::Pending' 'an unhandled failure is re-armed'
kernel_mutant resume_decision vb_runtime/src/shard/resume_decision.rs \
    '    } else if !resumable || retry_owned {
        ResumeDecision::NotResumable
    } else if live_boundary {
        ResumeDecision::AlreadySuspended
    } else {
        ResumeDecision::Drive
    }
}' '    } else if !resumable {
        ResumeDecision::NotResumable
    } else if live_boundary {
        ResumeDecision::AlreadySuspended
    } else {
        ResumeDecision::Drive
    }
}' 'a run that owes a retry is driven'
kernel_mutant startup_discovery_decision vb_storage/src/journal/startup_discovery/decision.rs \
    '    if damaged {' '    if damaged && !over {' 'a damaged run counts as finished'
kernel_mutant step_edge vb_core/src/workflow/step_edge.rs \
    '    next == previous || successor_found' '    next >= previous || successor_found' 'a forward jump is allowed'
kernel_mutant value_store_invariant vb_core/src/value_store/arena_cap.rs \
    '    cap == 0 || total < cap' '    cap == 0 || total <= cap' 'one entry over the cap'
kernel_mutant step_offset vb_core/src/ids/offset.rs \
    'index.checked_add(by)' 'index.checked_add(0)' 'an offset is lost'
kernel_mutant replay_sequence vb_storage/src/codec/sequence.rs \
    '} else if actual != expected {' '} else if actual < expected {' 'a missing row is not seen'
kernel_mutant replay_sequence vb_storage/src/codec/sequence.rs \
    'seq.checked_add(1)' 'Some(seq.saturating_add(1))' 'the last sequence number repeats'
kernel_mutant idempotency_decision vb_storage/src/admission/repeat_safety.rs \
    '    !has_effect || (retry_allowed && repeat_is_harmless)' '    !has_effect || repeat_is_harmless' 'an action that forbids retry is admitted'
kernel_mutant recovery_verification vb_storage/src/recovery/types/cannot_resume_reason.rs \
    '            return Some(CannotResumeClass::PendingAsks);' '            return Some(CannotResumeClass::PendingTimers);' 'a pending ask is called a timer'
kernel_mutant capability_artifact_model vb_runtime/src/admission/decision.rs \
    '    } else if !proof_names_artifact {' '    } else if false {' 'the proof of another artifact is accepted'
kernel_mutant capability_artifact_model vb_runtime/src/admission/decision.rs \
    '    required == granted
}' '    required <= granted
}' 'an extra capability is granted'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '    epoch > 1
        && offered.run_attempt == epoch' '    epoch >= 1
        && offered.run_attempt == epoch' 'the first run permits an exhausted same-sequence reset'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '        && offered.attempt == 1
        && offered.sequence == call' '        && offered.attempt >= 1
        && offered.sequence == call' 'the scalar reset accepts a later attempt'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '        && same_payload
        && start.row.checked_add(1)' '        && start.row.checked_add(1)' 'operator redrive changes the ABI or payload'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '        && old.run_attempt.checked_add(1) == Some(offered.run_attempt)' '        && old.run_attempt < offered.run_attempt' 'operator redrive skips a run attempt'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '        && offered.attempt == 1
        && offered.capacity == old.capacity' '        && offered.attempt > 0
        && offered.capacity == old.capacity' 'operator redrive keeps a spent attempt'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '        !completed && !retry_owed' '        !completed' 'a retry that is owed is overtaken'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '        && offered.sequence > old.sequence
}' '        && offered.sequence >= old.sequence
}' 'a sequence number is used twice'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    'crossed: search.crossed || (restarted && body <= step && step < control)' 'crossed: search.crossed || restarted' 'a loop beside the step counts'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '    settled && continues && dispatches && crossed
}' '    settled && continues && dispatches
}' 'no loop is needed'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '    offered == reached || (new_call && offered == 1)' '    offered == reached || offered == 1' 'a retry starts the count again'
kernel_mutant idempotency_replay_tracker vb_storage/src/recovery/invocation_kernel.rs \
    '    offered == reached || (new_call && offered == 1)' '    offered == reached' 'recovery refuses a pass that starts at its first attempt'
kernel_mutant action_record vb_storage/src/recovery/action_record_kernel.rs \
    '        (_, Held::Nothing) if resolved => Verdict::Blocked,
' '' 'a failed action is completed'
kernel_mutant action_record vb_storage/src/recovery/action_record_kernel.rs \
    'matches!(schedule, Held::Same) && !granted' 'matches!(schedule, Held::Same)' 'a retry is granted twice'
kernel_mutant run_frame_invariant vb_core/src/frame/dimensions.rs \
    '    } else if first >= steps {' '    } else if first > steps {' 'a run starts after its last step'
kernel_mutant replay_push_limit vb_storage/src/journal/replay/push_limit.rs \
    '    held < limit' '    held <= limit' 'one row over the replay limit'
kernel_mutant batch_bytes vb_storage/src/batch/stage_guard.rs \
    'if total > max =>' 'if total > max && held > 0 =>' 'an oversized first row is staged'
kernel_mutant delivery_settlement vb_runtime/src/shard/delivery.rs \
    'if live || submission_queued {' 'if live {' 'a cancel overtakes its own submission'
kernel_mutant connection_policy vb_ipc/src/server/connection_policy.rs \
    '} else if fresh < held {' '} else if fresh <= held {' 'a client of this turn is displaced'
kernel_mutant shard_turns vb_runtime/src/shard/turn.rs \
    'passed.run >= patience {
        Some(WorkClass::Run)' 'passed.run > patience {
        Some(WorkClass::Run)' 'a ready run waits one turn too long'
kernel_mutant tick_row_budget vb_runtime/src/engine/drive/tick_rows.rs \
    'Some(room) => worst_case <= room,' 'Some(room) => room > 0,' 'a step starts without room for its rows'
kernel_mutant value_charge vb_core/src/value_store/charge.rs \
    'Some(total) if total <= limit => Some(total),' 'Some(total) if used <= limit => Some(total),' 'an entry is taken past the byte limit'
kernel_mutant frame_pool_keep vb_runtime/src/frame_pool/keep.rs \
    'Some(room) if pooled <= room => Keep::Store,' 'Some(_) => Keep::Store,' 'the pool grows past its limit'
kernel_mutant run_attempt vb_storage/src/recovery/run_attempt_kernel.rs \
    '                && !in_flight
' '' 'a retry is granted over a live action'
kernel_mutant fencing_kernel vb_runtime/src/shard/fencing_kernel.rs \
    '    if journaled > counter {' '    if journaled < counter {' 'recovery lowers the fence counter'
kernel_mutant failure_kernel vb_runtime/src/shard/failure_kernel.rs \
    '} else if run_attempt == u16::MAX {' '} else if run_attempt == 0 {' 'a retry is offered after the last attempt'
kernel_mutant handler_chain vb_core/src/engine/signals/handler_chain.rs \
    'StepState::Succeeded if owned => ChainStep::Recovered' 'StepState::Succeeded => ChainStep::Recovered' 'a handler outside the region recovers'
kernel_mutant handler_chain vb_core/src/frame/rearm_bounds.rs \
    '    current < handler && handler <= control
' '    current <= handler && handler <= control
' 'a step is its own handler'
kernel_mutant runtime_quota vb_runtime/src/quota/account.rs \
    'Some(total) if total > limit => Reserve::Over(total),' 'Some(total) if used > limit => Reserve::Over(total),' 'the last reservation passes the limit'
kernel_mutant ticket_authority vb_runtime/src/shard/ticket_kernel.rs \
    '    } else if attempt < current {
        AttemptVerdict::StaleAttempt
' '    } else if attempt.saturating_add(1) < current {
        AttemptVerdict::StaleAttempt
' 'the attempt before the last is taken'
kernel_mutant queue_room vb_storage/src/queue/writer/pending_room.rs \
    'Some(total) if total > limit' 'Some(total) if total >= limit' 'deny an exact byte fit'
kernel_mutant queue_room vb_storage/src/queue/writer/pending_room.rs \
    'pending.checked_sub(written)' 'Some(pending.saturating_sub(written))' 'excess retirement goes unnoticed'
kernel_mutant queue_room vb_storage/src/queue/writer/pending_room.rs \
    'Some(free) if wanted > free => Places::Full,' 'Some(0) => Places::Full,' 'a group passes the queue capacity'
kernel_mutant gate_window vb_runtime/src/manual_gate/window.rs \
    'Some(deadline) if at > deadline' 'Some(deadline) if at >= deadline' 'the deadline itself is late'
kernel_mutant retry_backoff vb_runtime/src/engine/retry_math/backoff.rs \
    'Some(next) if left > 1 =>' 'Some(next) if left > 0 =>' 'one attempt too many'
kernel_mutant journal_ledger vb_runtime/src/shard/journal_ledger.rs \
    'Some(limit) => bytes > limit,' 'Some(limit) => bytes > limit.saturating_add(1),' 'one byte over the journal budget'
kernel_mutant checkpoint_due vb_runtime/src/shard/checkpoint_due.rs 'paused && every != 0' 'paused || every != 0' 'ignore checkpoint pause or disabled interval'
kernel_mutant checkpoint_due vb_runtime/src/shard/checkpoint_due.rs 'rows.saturating_sub(last) >= every' 'rows.saturating_sub(last) > every' 'miss exact checkpoint threshold'
kernel_mutant checkpoint_due vb_runtime/src/shard/checkpoint_due.rs 'next.saturating_add(256)' 'next.saturating_add(257)' 'advance one extra row per turn'
kernel_mutant run_limits vb_runtime/src/shard/run_limits.rs \
    'attempt.saturating_sub(1) <= retries' 'attempt <= retries' 'charge the first attempt as a retry'
kernel_mutant run_limits vb_runtime/src/shard/run_limits.rs \
    '        Some(left) => Some(left),' '        Some(_) => Some(tick),' 'the last tick takes a full budget'
kernel_mutant migration_merge vb_runtime/src/shard/types/migration/merge_kernel.rs \
    'lower(lower(target.retained_depth, source.retained_depth), depth)' 'lower(target.retained_depth, depth)' 'the depth of the source shard is forgotten'
kernel_mutant snapshot_tail vb_storage/src/recovery/hydrate/tail_kernel.rs \
    'Some(next) if row == next' 'Some(next) if row >= next' 'a missing row after a snapshot is not seen'
kernel_mutant run_lifetime vb_core/src/budget/lifetime_kernel.rs \
    '    now > deadline
' '    now >= deadline
' 'a run ends a moment too early'
kernel_mutant queue_depth vb_runtime/src/shard/queue_depth.rs \
    'Some(limit) if waiting >= limit => None,' 'Some(limit) if waiting > limit => None,' 'a run gets one waiting command too many'
kernel_mutant await_deadline vb_runtime/src/shard/await_deadline.rs \
    'left.saturating_add(1)' 'full_ms' 'a restart waits the full length again'
kernel_mutant action_key vb_core/src/action/key_round.rs \
    'wrapping_add(field)' 'wrapping_add(field & 0xff)' 'steps 256 apart share a key'
kernel_mutant issued_actions vb_runtime/src/shard/issued.rs \
    'if call.step != before.last.step || call.seq != before.last.seq {' 'if call.step != before.last.step {' 'the passes of a loop count as one ticket'
kernel_mutant issued_actions vb_runtime/src/shard/issued.rs \
    'before.tickets == 0 || (call.step == before.last.step && call.seq == before.last.seq)
}' 'before.tickets == 0 || call.step == before.last.step
}' 'a pass goes on with the attempts of the one before it'
kernel_mutant older_limits vb_core/src/budget/older_limits.rs \
    'if recorded == same_for_all && recorded < required' 'if recorded < required' 'a foreign step cap is raised'
kernel_mutant older_limits vb_core/src/budget/older_limits.rs \
    'if passes.cost < ceiling.cost {' 'if passes.cost != ceiling.cost {' 'the passes of a loop take its plan over the ceiling'
kernel_mutant recovered_attempt vb_runtime/src/runtime/recovery_product/attempt_kernel.rs \
    'if at.just_failed && attempt == next' 'if attempt == next' 'an attempt is granted without a failure'
kernel_mutant generation_range vb_runtime/src/shard/generation_range.rs \
    'Some((base, base.checked_add(width)?))' 'Some((base, base.checked_add(width)?.saturating_add(1)))' 'two shards share a timer generation'
kernel_mutant retry_tail vb_runtime/src/runtime/retry_recovery/validation/tail_kernel.rs \
    $'(Phase::Waited, TailRow::ActionScheduled) => Some(Phase::Scheduled),\n        _ => None,\n    }\n}' \
    $'(Phase::Waited | Phase::Scheduled, TailRow::ActionScheduled) => Some(Phase::Scheduled),\n        _ => None,\n    }\n}' \
    'one timer schedules two attempts'
kernel_mutant append_baseline vb_storage/src/journal/append_baseline.rs \
    'Some(first) if first < snapshot => first,' 'Some(_) => 0,' 'a removed row can be written again'
kernel_mutant append_place vb_storage/src/journal/append_place.rs \
    '(_, _) => false,' '(_, _) => true,' 'a row behind a hole is taken'
kernel_mutant history_room vb_runtime/src/shard/history_room.rs \
    'Some(usable) => serving <= usable,' 'Some(_) => true,' 'a run is served without room for its rows'
kernel_mutant replay_attempt vb_storage/src/recovery/replay/attempt_kernel.rs \
    'or_first(attempt) < newest' 'or_first(attempt) <= newest' 'the rows of the running attempt are dropped'
kernel_mutant iteration_bounds vb_runtime/src/primitives/iteration_bounds.rs \
    '    cursor < count' '    cursor <= count' 'past-end item'
kernel_mutant lane_limits vb_runtime/src/engine/execute/lane_limits.rs \
    '    done < total' '    done <= total' 'terminal cursor accepted'
kernel_mutant loop_guards vb_runtime/src/engine/drive/loop_guards.rs \
    '    done && (latched || (optional && empty))' '    done && (latched || optional)' 'a touched skipped region passes'
kernel_mutant evidence_route vb_runtime/src/engine/drive/evidence_route.rs \
    '    present && !duplicate' '    present || !duplicate' 'absent slot emitted'
kernel_mutant action_bounds vb_core/src/action/action_bounds.rs \
    '    size <= limit' '    size < limit' 'boundary violation in payload'
kernel_mutant query_bounds vb_runtime/src/queries/query_bounds.rs \
    '        MAX_SET_ASIDE_PAGE' '        MAX_SET_ASIDE_PAGE - 1' 'shorten oversized pages by one'
kernel_mutant dispatch_guard vb_runtime/src/action/dispatch_guard.rs \
    '    actual <= limit' '    actual < limit' 'boundary violation in input_fits'
kernel_mutant value_bounds vb_core/src/value_store/value_bounds.rs \
    '    count <= limit' '    count < limit' 'boundary violation in within'
kernel_mutant ticket_match vb_core/src/action/ticket_match.rs \
    '    attempt > 0 && attempt <= capacity' '    attempt > 0 && attempt < capacity' 'boundary violation in permitted'
kernel_mutant name_rules vb_core/src/action/name_rules.rs \
    '    bytes <= limit' '    bytes < limit' 'boundary violation in bounded'
kernel_mutant branch_bounds vb_runtime/src/primitives/branch_bounds.rs \
    '    target < count' '    target <= count' 'boundary violation in valid'
kernel_mutant operand_bounds vb_core/src/engine/expr_eval/operand_bounds.rs \
    '    capacity <= maximum' '    capacity < maximum' 'boundary violation in fits'
kernel_mutant operand_policy vb_core/src/engine/operand_policy.rs \
    '    index < count' '    index <= count' 'boundary violation in remaining'
kernel_mutant lane_owner vb_runtime/src/engine/lane_owner.rs \
    '    previous < candidate' '    previous > candidate' 'boundary violation in prefer'
kernel_mutant step_route vb_runtime/src/engine/step_route.rs \
    '    count != 0' '    count > 1' 'boundary violation in contracted'
kernel_mutant action_secrecy vb_core/src/action/action_secrecy.rs \
    '    repeated && (secret || derived)' '    repeated || secret || derived' 'clean input becomes secret-derived'
kernel_mutant taint_read vb_core/src/frame/taint_read.rs \
    'Some(true) if marked => Read::Present' 'Some(true) => Read::Present' 'unmarked value admitted'
kernel_mutant finite_bits vb_core/src/value/finite_bits.rs \
    '    bits & exponent != exponent' '    bits != exponent' 'negative infinity accepted'
kernel_mutant nested_bounds vb_core/src/engine/validate/nested_bounds.rs \
    '    index < count && index != join' '    index <= count && index != join' 'boundary violation in eligible'
kernel_mutant transport_guard vb_runtime/src/primitives/collect/transport_guard.rs \
    '    entries_empty && lineages_empty' '    entries_empty || lineages_empty' 'accept one nonempty table'
kernel_mutant collect_identity vb_runtime/src/primitives/collect/page_identity.rs '    current == observed' '    current >= observed' 'a stale page is accepted'
kernel_mutant collect_pages vb_runtime/src/primitives/collect/page_kernel.rs '    elapsed <= limit' '    elapsed < limit' 'exact deadline rejected'
kernel_mutant collect_pages vb_runtime/src/primitives/collect/page_kernel.rs \
    'Some(left) if size <= left =>' 'Some(_) =>' 'a page ends behind the last item'
kernel_mutant budget_origin vb_runtime/src/recovery/accounting/origin_kernel.rs \
    'if seq == at.next_seq && !at.closed && !at.origin => next,' 'if seq == at.next_seq && !at.origin => next,' 'a budget starts again behind work'
kernel_mutant open_boundary vb_runtime/src/shard/boundary_kernel.rs \
    'may_time_out && standing == named && matches!(pause, Pause::Asking)' 'may_time_out && standing == named' 'a timeout ends an answered question'
kernel_mutant run_table vb_runtime/src/shard/run_table.rs \
    '    held < capacity' '    held <= capacity' 'a shard takes one run too many'
kernel_mutant fencing_kernel vb_runtime/src/shard/fencing_kernel.rs \
    'Some(latest) => token == 0 || token == latest,' 'Some(latest) => token <= latest,' 'an earlier fence may still act'
kernel_mutant budget_finalize vb_core/src/budget/finalize.rs \
    '(u64::from(slots), default_lifetime_seconds())' '(u64::from(slots), 0)' 'a workflow has no run time'
kernel_mutant error_parity vb_compile/src/mod_compile_lowering/generic_body_values.rs \
    'None => previous,
    }' 'None => None,
    }' 'the last body value is lost'
kernel_mutant source_store vb_runtime/src/recovery/full/product/source_store.rs \
    '    !has_store && !retry' '    !retry' 'replace retained or replayed values'
kernel_mutant source_store vb_runtime/src/recovery/full/product/source_store.rs \
    '    !has_store && !retry' '    !has_store' 'give retry a second store'
kernel_mutant source_store vb_runtime/src/recovery/full/product/source_store.rs \
    '    !has_store && !retry' '    false' 'omit the implicit source store'
kernel_mutant checkpoint_fit vb_runtime/src/runtime/checkpoint_startup/fit.rs \
    '    same_run && key == covered && key == journal_last && same_digest' '    same_run && key == covered && key == journal_last' 'accept a different past'
kernel_mutant checkpoint_fit vb_runtime/src/runtime/checkpoint_startup/fit.rs \
    'index.checked_add(1)' 'Some(index)' 'replay the last covered row twice'
kernel_mutant checkpoint_choice vb_runtime/src/runtime/checkpoint_startup/choice.rs \
    '    enabled && !shadow && selected' '    enabled && selected' 'make shadow authoritative'
kernel_mutant checkpoint_choice vb_runtime/src/runtime/checkpoint_startup/choice.rs \
    '    on && selected && refused && clean' '    on && selected && refused' 'retry after failed cleanup'
kernel_mutant scalar_sequence vb_storage/src/recovery/complete_scalar/driver/events/row_sequence.rs \
    'last.checked_add(1) == Some(seq)' 'last.wrapping_add(1) == seq' 'wrap a scalar sequence at MAX'
kernel_mutant scalar_sequence vb_storage/src/recovery/complete_scalar/driver/events/row_sequence.rs \
    '            None => true,' '            None => seq == 0,' 'reject a nonzero suffix start'
kernel_mutant scalar_prefix vb_storage/src/recovery/complete_scalar/driver/events/prefix_barrier.rs \
    'was_closed || !header' '!header' 'reopen a closed admission prefix'
kernel_mutant recovered_evidence vb_runtime/src/recovery/full/admission/evidence.rs \
    'else if !input {' 'else if !policy {' 'accept a missing input when pinned'
kernel_mutant recovered_evidence vb_runtime/src/recovery/full/admission/evidence.rs \
    'Some(false) => Err(PolicyError::Mismatch),' 'Some(false) => Ok(()),' 'accept a mismatched policy'
kernel_mutant replay_ending vb_storage/src/recovery/replay/core/full/terminal/ending.rs \
    'terminal && row == current' 'terminal && row <= current' 'take a stale ending'
kernel_mutant budget_cover vb_runtime/src/recovery/full/admission/budget_cover.rs \
    '    if recorded.run_time == 0 || recorded.run_time > needed.run_time {' '    if recorded.run_time > needed.run_time {' 'a run without a run time goes on'
kernel_mutant step_charge vb_runtime/src/recovery/full/step_charge.rs \
    '| (Stage::Waiting, Row::WaitResolved(_)) => Some((Stage::Ready, Charge::Keep)),' '| (Stage::Waiting, Row::WaitResolved(_)) => Some((Stage::Ready, Charge::One)),' 'a wait counts again where it ends'
kernel_mutant handler_reach vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs \
    '(_, Row::Aside) => (true, stage),' '(_, Row::Aside) => (true, Stage::Failed),' 'a resume starts the handler again'
kernel_mutant handler_reach vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs \
    'Stage::Timed | Stage::Asking => Some(route.work),' 'Stage::Timed | Stage::Asking => Some(route.handler),' 'a wrapper that is done runs again'
kernel_mutant handler_reach vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs \
    '(Stage::WorkBegan, Row::Timed { step }) => (step == route.work, Stage::Timed)' \
    '(Stage::WorkBegan, Row::Timed { step }) => (step >= route.work, Stage::Timed)' 'the deadline of another step counts for the handler'
kernel_mutant handler_reach vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs \
    'Stage::Failed | Stage::HandlerBegan => Some(route.handler),' \
    'Stage::Failed => Some(route.handler), Stage::HandlerBegan => None,' 'a handler that began is given up'
kernel_mutant handler_reach vb_runtime/src/recovery/full/action_failure_routing/handler_reach.rs \
    '    route.work != route.handler
}' '    route.work >= route.handler
}' 'a step that is its own body leaves the work to itself'
kernel_mutant wrapped_step vb_core/src/engine/action_failure_route/wrapped_step.rs \
    '    failed == wrapper || failed == body
}' '    failed >= wrapper || failed == body
}' 'a handler answers for every later step'
kernel_mutant timer_table vb_runtime/src/shard/timer_table.rs \
    'move_slot(entries, at, len.saturating_sub(1), None)' 'move_slot(entries, at, at, None)' \
    'a removed timer leaves a gap instead of moving its successors'
kernel_mutant timer_table vb_runtime/src/shard/timer_table.rs \
    'move_slot(entries, from, to, Some(entry))' 'move_slot(entries, to, from, Some(entry))' \
    'a timer moves in the wrong direction'
kernel_mutant timer_table vb_runtime/src/shard/timer_table.rs \
    'replace_slot(entries, at, tail);' 'replace_slot(entries, last, tail);' \
    'the final owner does not fill the removed slot'
kernel_mutant succession vb_runtime/src/runtime/recovery_product/immediate_retry/succession.rs \
    '        && failed.attempt.checked_add(1) == Some(next.attempt)' '        && failed.attempt < next.attempt' 'a retry leaves attempts out'
kernel_mutant reschedule_kernel vb_runtime/src/runtime/retry_recovery/validation/reschedule_kernel.rs \
    'next.attempt == granted && next.capacity == failed.capacity && next.key == failed.key
}' 'next.attempt == granted && next.capacity >= failed.capacity && next.key == failed.key
}' 'a timer raises the number of attempts'
kernel_mutant replay_sequence vb_storage/src/codec/sequence.rs \
    '    key == envelope && key == event
}' '    key == event
}' 'the envelope may give another number'
kernel_mutant storage_submission_identity vb_storage/src/inputs/submission/storage_submission_identity.rs \
    '    artifact && evidence && input' '    artifact && input' 'stale verification evidence passes'
kernel_mutant submission_origin vb_storage/src/inputs/submission/submission_origin.rs \
    '    origin <= now' '    origin < now' 'reject an origin exactly at the current time'
kernel_mutant admission_binding vb_storage/src/inputs/admission_binding.rs \
    '    record == admitted && same_artifact' '    same_artifact' 'a different run uses the admission'
kernel_mutant schema_transition vb_storage/src/compat/schema_transition.rs \
    'if migration {' 'if migration && !replay {' 'replay takes priority over migration'
kernel_mutant schema_transition vb_storage/src/compat/schema_transition.rs \
    'Transition::Replay => Some(Refusal::ReplayOnly),' 'Transition::Replay => None,' 'replay permits live effects'
kernel_mutant batch_shape vb_storage/src/queue/writer/group/batch_shape.rs \
    '(true, true) => Admission::Invalid,' '(true, true) => Admission::Empty,' 'drop inputs on an empty batch'
kernel_mutant batch_shape vb_storage/src/queue/writer/group/batch_shape.rs \
    'else if batch_head(position) {' 'else if !batch_head(position) {' 'atomic members become starts'
kernel_mutant trim_scope vb_storage/src/keys/trim_scope.rs \
    '    owner == run' '    owner >= run' 'a larger run is accepted'
kernel_mutant trim_scope vb_storage/src/keys/trim_scope.rs \
    '    seq < cutoff' '    seq <= cutoff' 'include the snapshot boundary'
kernel_mutant emergency_deny vb_storage/src/journal/emergency_deny/marker.rs \
    '        _ => Marker::Malformed,' '        _ => Marker::Missing,' 'a damaged marker turns the deny off'
kernel_mutant artifact_numbers vb_storage/src/journal/artifact_acceptance/numbering.rs \
    '    last.checked_add(1)' '    Some(last.saturating_add(1))' 'the last number is given twice'
kernel_mutant generation_floor vb_runtime/src/shard/generation_floor.rs \
    '        None => (None, raise(shared, generation)),' '        None => (None, generation),' 'the retired generation falls'
kernel_mutant journal_ledger vb_runtime/src/shard/journal_ledger.rs \
    '    held.checked_add(by)' '    Some(held.saturating_add(by))' 'a counter stops at its largest value'
kernel_mutant parallel_capacity vb_core/src/frame/parallel_capacity.rs \
    'if within_limit(lanes, limit) {' 'if within_limit(in_flight, limit) {' 'a block starts more lanes than the limit'
kernel_mutant frame_size vb_ipc/src/frame_size.rs \
    '    header.checked_add(payload)' '    Some(header.wrapping_add(payload))' 'the length of a frame wraps'
kernel_mutant retry_rows vb_storage/src/recovery/complete_scalar/retry_rows.rs \
    $'Held::Start => End::TicketMissing,\n        Held::Timer => End::TimerOpen,\n        Held::TimerAndOne' \
    $'Held::Start => End::NoRetry,\n        Held::Timer => End::TimerOpen,\n        Held::TimerAndOne' \
    'a journal cut inside a retry counts as given up'
kernel_mutant retry_rows vb_storage/src/recovery/complete_scalar/retry_rows.rs \
    $'(Held::Timer, _) => Next::Wait(Held::TimerAndOne),\n        (Held::TimerAndOne, _) => Next::Wait(Held::TimerAndTwo),\n        (Held::Nothing, Row::Other)' \
    $'(Held::Timer | Held::TimerAndOne, _) => Next::Wait(Held::TimerAndTwo),\n        (Held::Nothing, Row::Other)' \
    'a late retry is decided one row early'
kernel_mutant run_ending vb_runtime/src/recovery/readers/ending_kernel.rs \
    'Some(ended) => newer(ended, attempt),' 'Some(ended) => ended,' 'the end of a retried run is missed'
kernel_mutant sole_admission vb_runtime/src/recovery/readers/admission_kernel.rs \
    'Admissions::One | Admissions::Many => Admissions::Many,' 'Admissions::One | Admissions::Many => Admissions::One,' \
    'a second admission is not seen'
kernel_mutant retry_decision vb_runtime/src/runtime/recovery_product/immediate_retry/decision_kernel.rs \
    '(Decision::Open, Row::StepRestarted) => Decision::Restarted,
        (Decision::Open |' '(Decision::Open, Row::StepRestarted) => Decision::Taken,
        (Decision::Open |' 'a retry without its ticket counts as decided'
kernel_mutant pending_ticket vb_runtime/src/recovery/full/pending/held_kernel.rs \
    '(Held::Refused, _) | (_, Row::Invalid) | (Held::Ticket, Row::Scheduled { same: false }) => {' \
    '(Held::Refused, _) | (_, Row::Invalid) => {' \
    'a forged second ticket replaces the first'
kernel_mutant open_schedule vb_runtime/src/recovery/full/schedule_kernel.rs \
    'Some((_, of)) if of == attempt => None,
            _ => open,
        },
    }
}' 'Some(_) => None,
            None => open,
        },
    }
}' 'the end of an older wait closes the newest one'
kernel_mutant retry_timer_rows vb_runtime/src/runtime/retry_recovery/timer_kernel.rs \
    '        (_, Row::Checkpoint) => Tail::Absent,
        (Tail::Rows(rows), Row::Other)' '        (_, Row::Checkpoint) => at,
        (Tail::Rows(rows), Row::Other)' 'a timer of the attempt before still counts'
kernel_mutant handler_start vb_runtime/src/recovery/full/handler_start_kernel.rs \
    '        (_, Move::None) => before,
        (_, Move::ActionFailed(step)) => LastMoves::Failed(step),
        (LastMoves::Failed(failed), Move::Started(step)) => LastMoves::StartedBehind(failed, step),
        (_, Move::Started' '        (_, Move::None) => LastMoves::Other,
        (_, Move::ActionFailed(step)) => LastMoves::Failed(step),
        (LastMoves::Failed(failed), Move::Started(step)) => LastMoves::StartedBehind(failed, step),
        (_, Move::Started' 'the start of a server hides the failure'
kernel_mutant replay_pause vb_storage/src/recovery/complete_scalar/driver/pause.rs \
    'let bound = !loose.outcome_owed && !loose.ticket_chosen;' 'let bound = !loose.ticket_chosen;' \
    'an image forgets that a failure must end the run'
kernel_mutant image_envelope vb_runtime/src/recovery/image/envelope.rs \
    'Some(whole) if whole == total => Ok(end),' 'Some(whole) if whole <= total => Ok(end),' 'bytes behind an image are ignored'

expect_rejected_binding() {
    if audit_binding "$PWD" wiring > audit.log 2>&1; then
        echo "Survived: $1" >&2
        exit 1
    fi
    if ! grep -Fxq "ERROR: $2" audit.log; then
        cat audit.log >&2
        exit 1
    fi
    echo "Killed: $1"
}

# Slice 4, group B: the shard.
kernel_mutant timer_fire vb_runtime/src/shard/helpers/timer_fire.rs \
    '!matches!(deadline_to_now, Ordering::Greater)' '!matches!(deadline_to_now, Ordering::Less)' 'a timer fires early'
kernel_mutant timer_fire vb_runtime/src/shard/helpers/timer_fire.rs \
    'for_armed_timer && is_due(deadline_to_now)' 'for_armed_timer || is_due(deadline_to_now)' 'a delivery for a replaced timer acts'
kernel_mutant open_boundary vb_runtime/src/shard/boundary_kernel.rs \
    'delays_retry && named == standing
' 'delays_retry && named <= standing
' 'the timer of another step resolves a retry'
kernel_mutant open_boundary vb_runtime/src/shard/boundary_kernel.rs \
    'Awaited::Time => true' 'Awaited::Time => false' 'a wait rests without its timer'
kernel_mutant open_boundary vb_runtime/src/shard/boundary_kernel.rs \
    '(TimerUse::Wait, TimedStep::Wait { followed: false })' '(TimerUse::Wait, TimedStep::Wait { .. })' 'every wait ends its run'
kernel_mutant failure_route vb_runtime/src/shard/helpers/failure_route.rs \
    'None if handled => Route::Handler' 'None if handled => Route::RunFails' 'a handled failure ends the run'
kernel_mutant completion_fit vb_runtime/src/shard/helpers/completion_fit.rs \
    '} else if actual > limits.contract {' '} else if actual > limits.absolute {' 'an output above its contract is stored'
kernel_mutant completion_taint vb_core/src/value/taint.rs \
    'join_rank(supplied) >= join_rank(required)' 'join_rank(supplied) <= join_rank(required)' 'a worker may call a secret clean'
kernel_mutant timer_position vb_runtime/src/runtime/retry_recovery/validation/timer_position.rs \
    'prior.checked_add(1)' 'prior.checked_add(2)' 'accept a sequence gap'
kernel_mutant timer_position vb_runtime/src/runtime/retry_recovery/validation/timer_position.rs \
    '        && indexed == Some(next)' '        && indexed.is_some()' 'wrong next action attempt'
kernel_mutant timer_policy vb_runtime/src/runtime/retry_recovery/validation/timer_policy.rs \
    's.deadline.checked_sub(s.start)' 's.start.checked_sub(s.deadline)' 'reverse timer clock'
kernel_mutant timer_policy vb_runtime/src/runtime/retry_recovery/validation/timer_policy.rs \
    '        && s.next <= limit' '        && s.next < limit' 'reject final attempt'
kernel_mutant adjacent_failure vb_runtime/src/runtime/retry_recovery/validation/adjacent_failure.rs \
    'None => false,' 'None => true,' 'allow absent failure'
kernel_mutant adjacent_failure vb_runtime/src/runtime/retry_recovery/validation/adjacent_failure.rs \
    '&& row.3 == ticket.3' '&& row.3 <= ticket.3' 'accept earlier action failure'
kernel_mutant durable_admission vb_runtime/src/runtime/retry_recovery/validation/durable_admission.rs \
    '    a.artifact && a.policy && a.pin' '    a.artifact && a.policy' 'different policy pin accepted'
kernel_mutant durable_admission vb_runtime/src/runtime/retry_recovery/validation/durable_admission.rs \
    '    a.artifact && a.policy && a.pin && a.budget && a.grants && a.tenant' '    a.artifact && a.policy && a.pin && a.budget && a.grants' 'ignore tenant row'
kernel_mutant derived_admission vb_runtime/src/runtime/retry_recovery/validation/derived_admission.rs \
    'if !strict && !journaled {' 'if !strict {' 'journaled policy skips evidence'
kernel_mutant derived_admission vb_runtime/src/runtime/retry_recovery/validation/derived_admission.rs \
    'Evidence::CheckCompatibility => same_decision,' 'Evidence::CheckCompatibility => true,' 'ignore compatibility mismatch'
kernel_mutant admission_owner vb_runtime/src/run_checkpoint/admission_owner.rs \
    'if admitted != run {' 'if admitted > run {' 'accept smaller foreign run'
kernel_mutant admission_owner vb_runtime/src/run_checkpoint/admission_owner.rs \
    'else if !same_artifact {' 'else if same_artifact {' 'invert artifact comparison'
kernel_mutant image_identity vb_runtime/src/run_checkpoint/image_identity.rs \
    'else if !workflow {' 'else if !workflow && artifact {' 'artifact error masks workflow mismatch'
kernel_mutant image_identity vb_runtime/src/run_checkpoint/image_identity.rs \
    'frame.1 != plan.1 {' 'usize::from(frame.1 as u16) != plan.1 {' 'oversized slot count wraps to fit'
kernel_mutant retry_guard vb_runtime/src/run_checkpoint/retry_guard.rs \
    'if !pending || pc != retry {' 'if !pending && pc != retry {' 'single retry step mismatch admitted'
kernel_mutant retry_guard vb_runtime/src/run_checkpoint/retry_guard.rs \
    'else if attempts != states {' 'else if attempts < states {' 'extra attempt accepted'
kernel_mutant checkpoint_place vb_runtime/src/runtime/retry_recovery/checkpoint_place.rs \
    'if record.head != Some(record.at) {' 'if record.head.is_none() {' 'a spent checkpoint starts a second retry'
kernel_mutant gate_answer vb_runtime/src/shard/helpers/gate_answer.rs \
    'Some(owner) if owner != run => Found::OtherRun' 'Some(owner) if owner > run => Found::OtherRun' 'another run settles a gate'
kernel_mutant gate_answer vb_runtime/src/shard/helpers/gate_answer.rs \
    '!matches!(is_delegate, Some(false))' '!matches!(is_delegate, None)' 'anyone answers a gate that was handed over'
kernel_mutant gate_pause vb_runtime/src/shard/helpers/gate_pause.rs \
    'if waits_for_time || asks {' 'if waits_for_time && asks {' 'a gate opens beside an open question'
kernel_mutant gate_pause vb_runtime/src/shard/helpers/gate_pause.rs \
    '    guard.opened_at > guard.scheduled_at
' '    guard.opened_at < guard.scheduled_at
' 'a gate from before the action guards it'
kernel_mutant run_place vb_runtime/src/shard/helpers/run_place.rs \
    '    places.held || places.out || places.tracked
}' '    places.held || places.tracked
}' 'a run that is out for a step is started again'
kernel_mutant move_kernel vb_runtime/src/shard/types/migration/move_kernel.rs \
    'Some(total) if source.staged == 0 && target.waiting == total' 'Some(total) if source.staged == 0 && target.waiting <= total' 'a move that lost a command is kept'
kernel_mutant move_kernel vb_runtime/src/shard/types/migration/move_kernel.rs \
    '    } else if target < shards {' '    } else if target <= shards {' 'commands move to a shard that is not there'
kernel_mutant prefix_order vb_runtime/src/shard/lifecycle/owned_activation/prefix/order.rs \
    'if !same_run || seq != seen.next ||' 'if !same_run || seq < seen.next ||' 'a gap in the first rows is passed over'
kernel_mutant grant_route vb_runtime/src/runtime/registered_executor/gate_authority/grant_route.rs \
    '(Authority::Gate, true) => Check::Approval' '(Authority::Gate, true) => Check::NoGate' 'the approval of a gate is not looked up'
kernel_mutant grant_route vb_runtime/src/runtime/registered_executor/gate_authority/grant_route.rs \
    'Effect::Settles => Some(false),
        Effect::Nothing => Some(waits),
    }
}' 'Effect::Settles => Some(waits),
        Effect::Nothing => Some(waits),
    }
}' 'a call that ended still waits'
kernel_mutant run_order vb_runtime/src/shard/helpers/run_order.rs \
    '!matches!(phase, Phase::AtRest)' 'matches!(phase, Phase::New)' 'a run with work left is never driven again'
kernel_mutant retry_rule vb_runtime/src/shard/helpers/retry_rule.rs \
    '    } else if own_rule {' '    } else if !own_rule {' 'a retry with a check starts with its failure'
kernel_mutant retry_rule vb_runtime/src/shard/helpers/retry_rule.rs \
    'if limit > capacity { limit } else { capacity }' 'limit' 'a rule lowers the attempts of a ticket'
kernel_mutant capacity vb_runtime/src/shard/helpers/capacity.rs \
    '    places > 0 && places <= most' '    places <= most' 'a shard without places is built'
kernel_mutant contract_table vb_runtime/src/shard/contract_validation/contract_table.rs \
    '!retried || (promise.allowed && promise.harmless)' '!retried || (promise.allowed || promise.harmless)' 'an action that does harm twice is retried'
kernel_mutant timer_table vb_runtime/src/shard/timer_table.rs \
    '    has_timer || (used < capacity && used < places)' '    has_timer || (used < capacity || used < places)' 'a full table takes one more timer'
kernel_mutant call_mode vb_runtime/src/shard/helpers/call_mode.rs \
    '-> CallMode {
    if tried_again { mode } else { CallMode::Make }' '-> CallMode {
    if tried_again { mode } else { mode }' 'a run stands still behind a call that was looked up'
kernel_mutant call_mode vb_runtime/src/shard/helpers/call_mode.rs \
    '    if a_call_waits {' '    if !a_call_waits {' 'a call is made on both sides of a restart'
kernel_mutant ticket_authority vb_runtime/src/shard/ticket_kernel.rs \
    'step_runs && action == ticket_action' 'step_runs || action == ticket_action' 'a step is closed twice'
kernel_mutant ask_reply vb_runtime/src/shard/helpers/ask_reply.rs \
    '    same_question && slot == asked_slot' '    slot == asked_slot' 'an answer to an earlier question is taken'
kernel_mutant ask_reply vb_runtime/src/shard/helpers/ask_reply.rs \
    'if reply.secret && !room.secrets {' 'if reply.secret && room.secrets {' 'a secret answer goes where no secret may'
kernel_mutant completion_view vb_runtime/src/runtime/completion_observation/shown.rs \
    'Some(false) => Shown::Restricted' 'Some(false) => Shown::Value' 'a watcher sees a secret result'
kernel_mutant pending_authority vb_runtime/src/recovery/full/pending/pending_authority.rs \
    'row == ticket && run_attempt' 'row == expected && run_attempt' 'recover a foreign pending ticket'
kernel_mutant pending_authority vb_runtime/src/recovery/full/pending/pending_authority.rs \
    'run_attempt != 0 && issued' 'run_attempt != 0 || issued' 'ignore exhausted ticket capacity'
kernel_mutant boundary_range vb_runtime/src/recovery/full/boundary_range.rs \
    'seq < first' 'seq <= first' 'exclude the first retained row'
kernel_mutant boundary_range vb_runtime/src/recovery/full/boundary_range.rs \
    'seq > last' 'false' 'accept a row beyond the seed'
kernel_mutant boundary_range vb_runtime/src/recovery/full/boundary_range.rs \
    'None => prior,' 'None => false,' 'erase an earlier refusal without evidence'
kernel_mutant gate_preflight vb_runtime/src/shard/lifecycle/gate_preflight.rs \
    'legacy.saturating_add(bound)' 'legacy.saturating_add(0)' 'bound gates spend no slots'
kernel_mutant gate_preflight vb_runtime/src/shard/lifecycle/gate_preflight.rs \
    'else if staged >= slots' 'else if staged > slots' 'one gate beyond capacity'
kernel_mutant gate_preflight vb_runtime/src/shard/lifecycle/gate_preflight.rs \
    'if registered || repeated' 'if registered && repeated' 'miss a single conflict'
kernel_mutant gate_binding vb_runtime/src/shard/helpers/gate_binding.rs \
    '} else if compared.bound_attempt != compared.run_attempt {' '} else if compared.bound_attempt > compared.run_attempt {' 'an approval outlives a retry'
# Recheck the same pin and kernel pairs that passed the full baseline. The
# file name is only a prefilter: dst-verus must reject the named function.
# Non-caller fault injections still exercise the whole wiring audit.
reject_changed_caller() {
    local file=$1 name=$2 label=$3 pins
    while IFS= read -r pins; do
        [[ -n ${verified_bodies[$pins]:-} ]] || exit 1
        if ! gate callers "$PWD" "$pins" "${verified_bodies[$pins]}" >audit.log 2>&1; then
            if grep -Fxq "ERROR: $name in $file differs from its pinned use" audit.log; then
                echo "Killed: $label"
                return 0
            fi
            cat audit.log >&2
            exit 1
        fi
    done < <(grep -Fl -- "\"$file\"" "${!verified_bodies[@]}")
    echo "Survived or missing caller pin: $label ($name in $file)" >&2
    exit 1
}

caller_mutant() {
    local file="crates/$1"
    cp "$file" original.rs
    replace_once "$file" "$2" "$3"
    reject_changed_caller "$file" "$4" "$5"
    mv original.rs "$file"
}

source verification/verus/mutants/recovery_accounting_clock.sh
source verification/verus/mutants/recovery_arena_use.sh
source verification/verus/mutants/recovery_charge_match.sh
source verification/verus/mutants/recovery_completed_tail.sh
source verification/verus/mutants/recovery_handler_prefix.sh
source verification/verus/mutants/recovery_hydration_metadata.sh
source verification/verus/mutants/recovery_hydration_refusal.sh
source verification/verus/mutants/recovery_immediate_left.sh
source verification/verus/mutants/recovery_input_scope.sh
source verification/verus/mutants/recovery_optional_header.sh
source verification/verus/mutants/recovery_owned_candidate.sh
source verification/verus/mutants/recovery_owned_eligibility.sh
source verification/verus/mutants/recovery_pause_step.sh
source verification/verus/mutants/recovery_pending_capacity.sh
source verification/verus/mutants/recovery_pending_effect.sh
source verification/verus/mutants/recovery_pending_layout.sh
source verification/verus/mutants/recovery_replay_step_limit.sh
source verification/verus/mutants/recovery_scalar_ending.sh
source verification/verus/mutants/recovery_scalar_need.sh
source verification/verus/mutants/recovery_scheduled_match.sh
source verification/verus/mutants/recovery_seed_shape.sh
source verification/verus/mutants/recovery_selected_route.sh
source verification/verus/mutants/recovery_slot_provenance.sh
source verification/verus/mutants/recovery_summary_taint.sh
source verification/verus/mutants/recovery_suspension_range.sh
source verification/verus/mutants/recovery_timed_receipt.sh
source verification/verus/mutants/expression_failure.sh
source verification/verus/mutants/call_mode.sh

kernel_mutant query_bounds vb_runtime/src/queries/query_bounds.rs '    if limit > MAX_SET_ASIDE_PAGE {' '    if limit < MAX_SET_ASIDE_PAGE {' 'reverse the set-aside limit'
caller_mutant vb_ipc/src/server/handlers/queries.rs 'vb_runtime::queries::clamp_set_aside_limit(limit)' 'limit' handle_list_set_aside 'allow an unbounded set-aside page'
caller_mutant vb_storage/src/keys/decode.rs 'Ok(StorageKey::RunCheckpoint { run, seq })' 'Ok(StorageKey::RunSnapshot { run, seq })' decode_storage_key 'confuse checkpoint with legacy snapshot'
caller_mutant vb_runtime/src/recovery/readers/ending.rs 'ending_kernel::is_over(self.0)' 'false' is_over 'ignore that the run ended'
caller_mutant vb_runtime/src/runtime/checkpoint_worker/progress.rs 'high_water(self.saved, self.too_large)' 'self.saved' interval_base 'retry oversized checkpoints on every row'
caller_mutant vb_runtime/src/runtime/checkpoint_worker/progress.rs 'due(rows, self.interval_base(), every, true)' 'due(rows, self.attempted, every, true)' ready 'count a mid-step attempt as a published pause'
caller_mutant vb_runtime/src/runtime/checkpoint_worker.rs 'outcome == CheckpointTurn::Stored' 'outcome != CheckpointTurn::Stored' step 'publish failed checkpoint progress'
caller_mutant vb_runtime/src/runtime/checkpoint_worker.rs 'Arc::ptr_eq(&self.db, &db)' 'true' live 'allow another storage instance'
caller_mutant vb_runtime/src/runtime/checkpoint_worker.rs 'db.persist_strict()?;' 'let _ = ();' begin 'omit the sync fence'
caller_mutant vb_runtime/src/runtime/checkpoint_worker.rs 'checkpoint_due::end(start, self.target.rows)' 'self.target.rows' advance 'replay all remaining rows at once'
caller_mutant vb_runtime/src/runtime/checkpoint_worker.rs 'self.every, image.is_some()' 'self.every, true' push 'forget the last safe pause'
caller_mutant vb_runtime/src/runtime/checkpoint_worker.rs 'bytes.len() <= cap' 'bytes.len() >= cap' write 'publish an oversized checkpoint'
caller_mutant vb_runtime/src/recovery/full/pending/validate.rs '        event.ticket.capacity,' '        event.ticket.attempt,' validate_pending_action_ticket_event 'ignore pending ticket capacity'
caller_mutant vb_runtime/src/recovery/full.rs 'state.pending_asks, ask, first, last' 'state.pending_asks, timer, first, last' mark_pending_action_range 'use timer evidence for an ask'
caller_mutant vb_runtime/src/shard/lifecycle/recovery_store.rs 'checkpoint.is_some(), is_retry' 'checkpoint.is_some(), false' restore 'ignore retry hydration conflict'
caller_mutant vb_runtime/src/shard/lifecycle/gate_restore.rs 'shard.bound_open_gates.len(),' '0,' new 'ignore occupied bound gates'
caller_mutant vb_runtime/src/shard/lifecycle/gate_restore.rs 'self.ids.contains(&gate.id),' 'false,' validate 'ignore duplicate in recovery batch'
caller_mutant vb_core/src/workflow/resource_limits.rs 'fits_count(actual, declared)' 'fits_count(declared, actual)' check_actual_within_declared 'reversed declaration'
caller_mutant vb_core/src/root_bundle/validation.rs 'admits(blob_len, limit)' 'admits(limit, blob_len)' validate_blob 'reverse blob check'
caller_mutant vb_core/src/workflow/concurrent/lane_walk.rs 'tighten(entry.get(), bound, step.get())' 'tighten(entry.get(), bound, entry.get())' boundary 'ignore sibling'
caller_mutant vb_core/src/workflow/constraints.rs 'accepts(lower, upper, value)' 'accepts(lower, upper, lower)' contains 'ignore input'
caller_mutant vb_core/src/workflow/slot_flow/mod.rs 'readable(self.checking, fact.absent)' 'readable(false, fact.absent)' read 'skip absent check'
caller_mutant vb_core/src/workflow/lifecycle.rs 'permits(state, cmd)' 'permits(state, LifecycleCommand::Cancel)' check_lifecycle_transition 'treat every command as cancel'
caller_mutant vb_core/src/workflow/concurrent/peaks.rs 'peak(result.frames, req.frames)' 'peak(result.frames, req.groups)' roots 'mix peak dimensions'
caller_mutant vb_core/src/workflow/repeat_counter_ownership.rs '*check_done == *start_done,' 'true,' is_paired_check 'accept wrong repeat exit'
caller_mutant vb_core/src/workflow/ir_profile.rs 'super::concurrent_ownership::is_start(kind),' 'false,' is_concurrent 'miss start'
caller_mutant vb_core/src/workflow/source_metadata.rs 'consistent(declared, self.symbols_count)' 'consistent(declared, declared)' validate_symbols_count 'trust declared count'
caller_mutant vb_core/src/workflow/concurrent/pair.rs 'available(join.as_usize(), next.as_usize())' 'available(next.as_usize(), join.as_usize())' check_continuation 'reverse continuation'
caller_mutant vb_core/src/root_bundle/graph/walk.rs 'child_state.color == Color::Gray' 'child_state.color == Color::White' process_child 'miss gray cycle'
caller_mutant vb_core/src/workflow/slot_flow/concurrent/fork.rs 'belongs(owner_id.get(), node.id.get())' 'belongs(owner_id.get(), owner_id.get())' seed 'foreign seed'
caller_mutant vb_core/src/workflow/input_constraint.rs 'self.presence.is_required(),' 'false,' requires_value 'all optional'
caller_mutant vb_core/src/workflow/source_metadata/secrets.rs '            runtime,' '            false,' check_roots 'allow missing runtime secret'
caller_mutant vb_core/src/workflow/concurrent/pair.rs 'src.retry.is_some(),' 'false,' validate_concurrent_pair 'discard start retry'
caller_mutant vb_core/src/workflow/expr_program.rs 'observe(required, depth)' 'observe(0, depth)' check_expr_stack_bound 'forget earlier peak'
# One wrong use of each kernel. E2 F2: the gate used to accept the first nine.
caller_mutant vb_runtime/src/runtime/retry_recovery/validation.rs \
    'pin: admission.policy_pin() == recorded.policy_pin(),' 'pin: true,' validate_admission_matches_rows 'trust checkpoint policy pin'
caller_mutant vb_runtime/src/runtime/retry_recovery/validation.rs \
    'admission.policy() == RuntimePolicy::Journaled,' 'false,' validate_derived_admission 'skip journaled authority'
caller_mutant vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs \
    'checkpoint.retry_step.get(),' 'step.get(),' validate_checkpoint_ticket_fields 'ignore checkpoint retry step'
caller_mutant vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs \
    'generation: timer.generation,' 'generation: seq,' validate_timer_policy 'trust schedule generation'
caller_mutant vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs \
    '        ticket.attempt,' '        ticket.run_attempt,' validate_failure_adjacency 'confuse run and action attempts'
caller_mutant vb_runtime/src/run_checkpoint.rs 'admission.run_id().get(),' 'run_id.get(),' validate_admission 'ignore foreign admission run'
caller_mutant vb_runtime/src/run_checkpoint/support.rs \
    $'usize::from(workflow.node_count()),\n            usize::from(workflow.slot_count()),' \
    $'usize::from(workflow.slot_count()),\n            usize::from(workflow.node_count()),' \
    validate_checkpoint_identity 'swap plan dimensions'
caller_mutant vb_runtime/src/run_checkpoint/support.rs \
    'checkpoint.frame.pc.get(),' 'checkpoint.retry_step.get(),' validate_checkpoint_retry_authority 'trust claimed retry instead of frame PC'
caller_mutant vb_ipc/src/server/connection_io.rs 'Ok(ReadProgress::Incomplete) => Ok(false)' 'Ok(ReadProgress::Incomplete) => Ok(true)' handle_readable 'close partial frames'
caller_mutant vb_ipc/src/server/dispatch.rs 'SubmitRun => handle_submit_run(header, payload, runtime, resolver)' 'SubmitRun => handle_submit_run(header, payload, runtime, None)' dispatch_payload 'lose the named workflow resolver'
caller_mutant vb_ipc/src/server/dispatch.rs '    dispatch_payload(header, payload, runtime, resolver)' '    dispatch_payload(header, payload, runtime, None)' dispatch_command_with_resolver 'drop resolver before dispatch'
caller_mutant vb_ipc/src/server/handlers/runs.rs 'if !super::submission_identity::matches_digest' 'if super::submission_identity::matches_digest' resolve_submission 'invert workflow identity'
caller_mutant vb_http/src/transport/body.rs 'b"identity", b"IDENTITY"' 'b"identity", b"identity"' check_encoding 'reject uppercase encoding'
caller_mutant vb_ipc/src/server/reactor.rs 'WouldBlock => AcceptOutcome::WouldBlock' 'WouldBlock => AcceptOutcome::Broken' accept_outcome 'idle listener misclassified as broken'
caller_mutant vb_http/src/workflows.rs 'projection_policy::countable(value)' 'projection_policy::countable(0)' try_from 'accept a negative workflow count'
caller_mutant vb_ipc/src/server/reactor.rs 'Some(Self::earliest(current, next))' 'Some(next)' effective_poll_timeout 'forget earlier clients'
caller_mutant vb_ipc/src/server/reactor.rs 'poll_policy::mode(self.has_ready_work(), self.accept_deferred)' 'poll_policy::mode(false, self.accept_deferred)' poll_turn 'ready clients sleep'
caller_mutant vb_http/src/observation.rs 'fits(text.len(), MAX_OBSERVED_HEADER_BYTES)' 'fits(0, MAX_OBSERVED_HEADER_BYTES)' copy_field 'ignore field size'
caller_mutant vb_http/src/lib.rs 'started.elapsed().as_nanos()' '0' observe_workflow_count 'ignore elapsed observation time'
caller_mutant vb_ipc/src/frame_types.rs 'complete(actual_len, expected_len)' 'complete(actual_len, actual_len)' new 'ignore declared length'
caller_mutant vb_ipc/src/server/handlers/runs.rs '!submit_policy::accepts(submit_kind(command), None)' '!submit_policy::accepts(Kind::Inline, None)' submit_resolved_workflow 'all commands can submit'
caller_mutant vb_ipc/src/server/handlers/runs.rs 'submit_kind(command), Some(kind)' 'submit_kind(command), None' decode_submit 'envelope ignored'
caller_mutant vb_ipc/src/server/ticket.rs 'answer_ticket::decode(ticket)?' 'answer_ticket::decode(0)?' answer_target_from_ticket 'all answers routed to step zero'
caller_mutant vb_ipc/src/server/handlers/command.rs 'admitted(answer.len(), MAX_ANSWER_ASK_BYTES)' 'admitted(0, MAX_ANSWER_ASK_BYTES)' handle_answer_ask 'oversized answer'
caller_mutant vb_ipc/src/server/handlers/command.rs 'admitted(output.len(), MAX_ACTION_OUTPUT_LEN)' 'admitted(0, MAX_ACTION_OUTPUT_LEN)' handle_complete_action 'oversized action output'
caller_mutant vb_ipc/src/server/handlers/command.rs 'admitted(error.len(), MAX_ACTION_ERROR_LEN)' 'admitted(0, MAX_ACTION_ERROR_LEN)' handle_fail_action 'oversized action error'
caller_mutant vb_ipc/src/server/handlers/runs.rs 'admitted(submit.input.len(), MAX_SUBMIT_INPUT_LEN)' 'admitted(0, MAX_SUBMIT_INPUT_LEN)' submit_input_error 'oversized submission'
caller_mutant vb_ipc/src/frame.rs 'admitted(payload_len, max_payload.get())' 'admitted(0, max_payload.get())' validate_frame_bounds 'unbounded frame'
caller_mutant vb_http/src/actions.rs 'observed.status(), observed.has_json_media_type()' 'observed.status(), true' project_workflow_count 'ignore media type'
caller_mutant vb_http/src/decode/limits.rs 'bounded(depth, MAX_DEPTH)' 'bounded(depth, MAX_INPUT_BYTES)' new 'use byte cap for nesting'
caller_mutant vb_http/src/transport.rs 'uri.scheme() == self.uri.scheme(),' 'true,' resolve 'ignore scheme drift'
caller_mutant vb_ipc/src/commands.rs 'classify(raw, reserved_mask,' 'classify(raw, 0,' validate 'ignore global mask'
caller_mutant vb_storage/src/recovery/hydrate_support/apply_action.rs 'frame.parallel_with(1)' 'frame.parallel_with(0)' \
    apply_action_scheduled_ticket 'record a ticket before checking its lane'
caller_mutant vb_storage/src/recovery/hydrate_support/apply_action.rs '.is_none())' '.is_some())' \
    apply_action_scheduled_ticket 'reject an already-held duplicate at capacity'
caller_mutant vb_storage/src/queue/writer/group.rs 'charge_batch(records, input_bytes)' 'charge_batch(records, 0)' \
    checked_batch_bytes 'retained inputs are free'
caller_mutant vb_storage/src/queue/writer/group.rs 'charge_batch(total, record_bytes)' 'charge_batch(Some(0), record_bytes)' \
    total_batch_record_bytes 'only the last row is billed'
caller_mutant vb_storage/src/records/status.rs 'return RunHeaderStatusClass::Unknown(raw)' 'return RunHeaderStatusClass::Unknown(0)' classify 'discard unrecognized status'
caller_mutant vb_storage/src/types/keys.rs 'matches!(self, Self::Other(_)),' 'false,' to_u8_checked 'permit custom state to impersonate submitted'
caller_mutant vb_storage/src/keys/shape.rs 'key_guard::usable_run(run.get())' 'key_guard::usable_run(1)' require_non_zero_run 'zero-run key is emitted'
caller_mutant vb_storage/src/keys/decode.rs 'let run_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 10..18)?);' 'let run_val = 1;' decode_storage_key 'status index invents a run'
caller_mutant vb_storage/src/inputs/owned.rs 'retained(actual.get(), expected.get(),' 'retained(expected.get(), expected.get(),' require_retained_identity 'substitute expected run'
caller_mutant vb_storage/src/inputs/owned/record.rs 'Read::Direct(record.source_digest() == source)' 'Read::Recovery' decode 'owned inputs bypass source binding'
caller_mutant vb_storage/src/inputs/owned/record.rs 'Read::Recovery,' 'Read::Direct(false),' decode_without_source 'require unavailable source during recovery'
caller_mutant vb_storage/src/inputs/owned/record.rs 'record.validate_admission(admission)?;' 'let _ = admission;' decode_admitted 'skip owned admission'
caller_mutant vb_storage/src/inputs/owned/retained.rs 'Read::Direct(record.source_digest() == source)' 'Read::Recovery' scalar 'scalar inputs bypass source binding'
caller_mutant vb_storage/src/inputs/owned/retained.rs 'Read::Recovery,' 'Read::Direct(false),' scalar_for_recovery 'reject valid scalar recovery'
caller_mutant vb_storage/src/inputs/owned/retained.rs 'record.validate_admission(admission)?;' 'let _ = admission;' admitted_run_inputs 'skip scalar admission'
kernel_mutant payload_bound vb_storage/src/payload_bound.rs '    size <= cap' '    size < cap' 'reject exact cap'
caller_mutant vb_storage/src/codec/header.rs 'validate_header_lengths(decoded.header_len, decoded.payload_len, max_payload_len)' \
    'validate_header_lengths(decoded.header_len, 0, max_payload_len)' validate_header_fields 'ignore declared size'
caller_mutant vb_storage/src/codec/payload.rs 'fits_payload(payload_len,' 'fits_payload(0,' payload_len_u32 'ignore encoded size'
kernel_mutant event_parity vb_storage/src/event_parity.rs '    } else if same {' '    } else if !same {' 'invert exact parity'
kernel_mutant event_parity vb_storage/src/event_parity.rs '    run != 0 && seq' '    run == 0 && seq' 'permit reserved run'
caller_mutant vb_storage/src/events/wire_compat.rs '        is_schema_one_envelope(envelope),' '        true,' classify_journal_envelope 'skip classifier schema'
caller_mutant vb_storage/src/events/validity.rs 'self.seq().get(),' '0,' is_valid 'ignore exhausted sequence'
caller_mutant vb_storage/src/codec/mod.rs 'crate::event_parity::Parity::Exact' 'crate::event_parity::Parity::Shared' validate_journal_event_record_kind 'write shared tags'
caller_mutant vb_storage/src/codec/mod.rs 'crate::event_parity::Parity::Mismatch' 'crate::event_parity::Parity::Shared' validate_decoded_journal_event_record_kind 'decode mismatched tags'
kernel_mutant receipt_guard vb_storage/src/receipt_guard.rs '    count < cap' '    count <= cap' 'overfill register'
kernel_mutant receipt_guard vb_storage/src/receipt_guard.rs '    size <= limit' '    size < limit' 'lose full receipt'
kernel_mutant receipt_guard vb_storage/src/receipt_guard.rs '    input && digest && ordinal' '    input && ordinal' 'skip receipt digest'
kernel_mutant receipt_guard vb_storage/src/receipt_guard.rs '    complete && equal' '    complete || equal' 'reuse conflicting receipt'
caller_mutant vb_storage/src/executor/register.rs 'room(meta.count,' 'room(0,' commit_effect 'ignore register count'
caller_mutant vb_storage/src/executor/register.rs 'record == expected' 'true' lookup 'skip receipt identity'
caller_mutant vb_storage/src/executor/receipt.rs 'intact(input, digest,' 'intact(input, true,' validate_record 'skip stored digest'
kernel_mutant stage_limit vb_storage/src/stage_limit.rs '    attempted <= limit' '    attempted < limit' 'exclude exact staged cap'
kernel_mutant stage_limit vb_storage/src/stage_limit.rs 'current.checked_add(extra)' 'current.checked_sub(extra)' 'subtract staged charge'
kernel_mutant stage_limit vb_storage/src/stage_limit.rs '    if aborted { 0 }' '    if aborted { staged }' 'expose aborted entries'
caller_mutant vb_storage/src/batch/artifact_acceptance.rs 'accumulate(self.staged_bytes,' 'accumulate(0,' stage_artifact_sequence 'forget staged charges'
caller_mutant vb_storage/src/batch/types.rs 'visible(self.aborted,' 'visible(false,' len 'expose aborted batch'
kernel_mutant input_projection vb_storage/src/input_projection.rs '    workflow && slots && inputs && resources' '    workflow && slots && inputs' 'omit resource projection'
kernel_mutant input_projection vb_storage/src/input_projection.rs '    } else if !roots {' '    } else if roots {' 'invert canonicality'
kernel_mutant input_projection vb_storage/src/input_projection.rs '    identity && digest' '    identity' 'ignore row digest'
kernel_mutant input_projection vb_storage/src/input_projection.rs '    sequence == owner' '    sequence >= owner' 'accept future owner'
caller_mutant vb_storage/src/inputs/owned/record.rs 'body.slots == workflow.slot_count(),' 'true,' restore 'ignore slot count'
caller_mutant vb_storage/src/inputs/owned/wire.rs 'self.body.digest()? == self.digest' 'true' validate_integrity 'ignore owned digest'
caller_mutant vb_storage/src/inputs/owned/wire.rs 'owner_matches(envelope.sequence,' 'owner_matches(0,' enforce_kind_parity 'discard owned sequence'
caller_mutant vb_storage/src/inputs/mod.rs 'self.workflow_digest == workflow.digest();' 'true;' validate_workflow 'ignore scalar workflow'
caller_mutant vb_storage/src/inputs/mod.rs 'owner_matches(envelope.sequence,' 'owner_matches(0,' enforce_kind_parity 'discard scalar sequence'
kernel_mutant ticket_guard vb_storage/src/ticket_guard.rs '    run_attempt != 0 && attempt != 0 && attempt <= capacity' '    run_attempt != 0 && attempt != 0 && attempt < capacity' 'exclude final grant'
kernel_mutant ticket_guard vb_storage/src/ticket_guard.rs '    next == expected && next <= capacity' '    next != expected && next <= capacity' 'skip expected attempt'
kernel_mutant ticket_guard vb_storage/src/ticket_guard.rs '    delay != 0 && delay <= maximum' '    delay != 0 && delay < maximum' 'exclude last delay'
kernel_mutant ticket_guard vb_storage/src/ticket_guard.rs '    version && generation && owner && size && key && digest' '    version && generation && owner && size && key' 'skip timer digest'
caller_mutant vb_storage/src/executor/authority.rs 'ticket.run_attempt,' '1,' validate 'grant zero run attempt'
caller_mutant vb_storage/src/retry_timer.rs 'self.next_attempt,' '1,' validate 'forget requested attempt'
caller_mutant vb_storage/src/retry_timer.rs 'self.scheduled_unix_ms,' '0,' validate 'substitute schedule'
kernel_mutant policy_owner vb_storage/src/policy_owner.rs '    outer == nested' '    outer <= nested' 'allow cross-run policy forwarding'
caller_mutant vb_storage/src/events/wire_deserialize_policy.rs 'matches_owner(run.get(), record.run.get())' 'matches_owner(run.get(), run.get())' deserialize_gate_decision 'skip record.run on read'
caller_mutant vb_storage/src/events/wire_deserialize_policy.rs 'matches_owner(run.get(), gate.run.get())' 'matches_owner(run.get(), run.get())' deserialize_gate_opened 'skip gate.run on read'
caller_mutant vb_storage/src/events/wire_deserialize_policy.rs 'matches_owner(run.get(), gate.gate.run.get())' 'matches_owner(run.get(), run.get())' deserialize_gate_opened_bound 'skip gate.gate.run on read'
caller_mutant vb_storage/src/events/wire_deserialize_policy.rs 'matches_owner(run.get(), record.record.run.get())' 'matches_owner(run.get(), run.get())' deserialize_gate_decision_bound 'skip record.record.run on read'
caller_mutant vb_storage/src/events/wire_deserialize_policy.rs 'matches_owner(run.get(), decision.ticket.run.get())' 'matches_owner(run.get(), run.get())' deserialize_policy_decision 'skip decision.ticket.run on read'
caller_mutant vb_storage/src/events/wire_serialize_policy.rs 'matches_owner(run.get(), record.run.get())' 'matches_owner(run.get(), run.get())' serialize 'skip record.run on write'
caller_mutant vb_storage/src/events/wire_serialize_policy.rs 'matches_owner(run.get(), gate.run.get())' 'matches_owner(run.get(), run.get())' serialize 'skip gate.run on write'
caller_mutant vb_storage/src/events/wire_serialize_policy.rs 'matches_owner(run.get(), gate.gate.run.get())' 'matches_owner(run.get(), run.get())' serialize 'skip gate.gate.run on write'
caller_mutant vb_storage/src/events/wire_serialize_policy.rs 'matches_owner(run.get(), record.record.run.get())' 'matches_owner(run.get(), run.get())' serialize 'skip record.record.run on write'
caller_mutant vb_storage/src/events/wire_serialize_policy.rs 'matches_owner(run.get(), decision.ticket.run.get())' 'matches_owner(run.get(), run.get())' serialize 'skip decision.ticket.run on write'
kernel_mutant admission_layout vb_storage/src/admission_layout.rs '        (true, false) => Layout::Bound' '        (true, false) => Layout::Legacy' 'drop input evidence'
caller_mutant vb_storage/src/events/wire_deserialize_run.rs 'read_admission(Layout::Legacy, variant)' 'read_admission(Layout::Both, variant)' deserialize 'invent evidence for legacy layout'
caller_mutant vb_storage/src/events/wire_deserialize_run.rs 'let (run, seq, artifact_digest, input_digest, granted_capabilities, policy) =' 'let (run, seq, input_digest, artifact_digest, granted_capabilities, policy) =' deserialize_bound_admission 'swap input and artifact'
caller_mutant vb_storage/src/events/wire_deserialize_run.rs 'let (run, seq, artifact_digest, policy_digest, granted_capabilities, policy) =' 'let (run, seq, policy_digest, artifact_digest, granted_capabilities, policy) =' deserialize_pinned_admission 'swap policy and artifact'
caller_mutant vb_storage/src/events/wire_deserialize_run.rs 'let (run, seq, artifact_digest, input_digest, policy_digest, granted_capabilities, policy) =' 'let (run, seq, artifact_digest, policy_digest, input_digest, granted_capabilities, policy) =' deserialize_pinned_admission_bound 'swap input and policy'
kernel_mutant admission_layout vb_storage/src/admission_layout.rs '        matches!(kind, Layout::Pinned | Layout::Both)' '        matches!(kind, Layout::Pinned)' 'drop bound policy'
caller_mutant vb_storage/src/events/identity.rs 'Layout::Both => RecordKind::RunAdmissionBoundPinned' 'Layout::Both => RecordKind::RunAdmission' record_kind 'mislabel both bindings'
caller_mutant vb_storage/src/events/wire_serialize_admission.rs 'matches!(pin, crate::RunPolicyPin::Pinned(_)),' 'false,' serialize_admission_payload 'omit on write'
caller_mutant vb_storage/src/events/wire_deserialize_run.rs 'fields(layout)' 'fields(crate::admission_layout::Layout::Legacy)' read_admission 'forget on read'
kernel_mutant event_route vb_storage/src/event_route.rs '    } else if step {' '    } else if !step {' 'invert step dispatch'
kernel_mutant event_route vb_storage/src/event_route.rs '    if carrier {' '    if !carrier {' 'invert carrier dispatch'
kernel_mutant event_route vb_storage/src/event_route.rs '    !(metadata || deadline || tenant || carrier)' '    !(metadata || tenant || carrier)' 'let deadline mask lifecycle'
caller_mutant vb_storage/src/events/wire_category.rs 'is_run_record(kind),' 'false,' journal_record_category 'drop run events'
caller_mutant vb_storage/src/events/wire_legacy_current.rs 'self.is_step_event(),' 'false,' category 'lose legacy step'
caller_mutant vb_storage/src/journal/incident/mod.rs 'matches!(event, JournalEvent::TenantAdmissionEvent { .. }),' 'false,' is_lifecycle_affecting 'include tenant admission'
kernel_mutant decode_path vb_storage/src/decode_path.rs '    kind != carrier' '    kind == carrier' 'accept forbidden carriers'
kernel_mutant decode_path vb_storage/src/decode_path.rs '    kind == decoded' '    kind >= decoded' 'accept wrong stable tag'
kernel_mutant decode_path vb_storage/src/decode_path.rs '    schema_one && (stable(kind, decoded) || shared)' '    stable(kind, decoded) || shared' 'ignore legacy schema'
caller_mutant vb_storage/src/events/wire_deserialize.rs 'ordinary(envelope.record_kind,' 'ordinary(0,' decode_journal_event_payload_for_envelope 'skip carrier check'
caller_mutant vb_storage/src/events/wire_deserialize.rs 'stable(envelope.record_kind,' 'stable(0,' decode_journal_event_payload_for_envelope 'skip stable match'
caller_mutant vb_storage/src/events/wire_deserialize.rs 'return decoded;' 'return decode_legacy_or_decode_error(envelope, payload, error);' decode_journal_event_payload_for_envelope 'retry ordinal decoding after a matching stable ticket tag'
caller_mutant vb_storage/src/events/wire_deserialize.rs 'stable_ticket_gate::eligible(envelope.record_kind, tag)' \
    'stable_ticket_gate::eligible(envelope.record_kind, envelope.record_kind)' \
    decode_stable_tag_legacy_action_ticket 'admit foreign stable ticket tags'
caller_mutant vb_storage/src/events/wire_deserialize.rs 'Ok(StableTagLegacyActionEvent(event))' 'Err(de::Error::custom("discard ticket"))' deserialize 'discard decoded stable legacy ticket'
caller_mutant vb_storage/src/events/wire_legacy.rs 'is_schema_one_shared_envelope_compatible(envelope, &event),' 'true,' decode_legacy_journal_event_payload 'permit every legacy alias'
kernel_mutant register_policy vb_storage/src/register_policy.rs 'timeout <= 60_000' 'timeout < 60_000' 'lose maximum timeout'
kernel_mutant register_policy vb_storage/src/register_policy.rs '    writes && external && key' '    writes && external' 'ignore retry key'
kernel_mutant register_policy vb_storage/src/register_policy.rs '    action && executor && version' '    action && executor' 'ignore executor version'
kernel_mutant register_policy vb_storage/src/register_policy.rs '    manifest && tested && timeout' '    manifest && timeout' 'skip duplicate proof'
kernel_mutant register_policy vb_storage/src/register_policy.rs '    receipt || (blocked && !reconcile)' '    receipt || blocked' 'recover blocked pack'
kernel_mutant register_policy vb_storage/src/register_policy.rs '    namespace == requested && key == target' '    namespace == requested' 'allow wrong target'
caller_mutant vb_storage/src/executor/catalog.rs 'pack.duplicate_ticket_test == self.checked.digest(),' 'true,' check_pack 'ignore duplicate ticket evidence'
caller_mutant vb_storage/src/executor/catalog.rs 'pack.scope.key,' 'scope.key,' issue_register_grant 'forget target key'
caller_mutant vb_storage/src/executor/catalog.rs 'class == RecoveryClass::ReconcileReceipt,' 'true,' require_receipt_recovery 'allow blocked receipt recovery'
caller_mutant vb_storage/src/executor/catalog.rs 'contract.required_capabilities.as_ref() == [cap],' 'true,' check_contract 'skip exact capability'
kernel_mutant pack_list vb_storage/src/pack_list.rs '    count != 0 && count <= maximum' '    count <= maximum' 'admit empty pack list'
kernel_mutant pack_list vb_storage/src/pack_list.rs '    previous < next' '    previous <= next' 'allow duplicate action'
kernel_mutant pack_list vb_storage/src/pack_list.rs '    count == expected' '    count >= expected' 'allow extra pack'
kernel_mutant pack_list vb_storage/src/pack_list.rs '    policy && count <= maximum && digest' '    policy && count <= maximum' 'skip artifact binding'
caller_mutant vb_storage/src/executor/packed.rs 'ordered(a.action.get(), b.action.get())' 'ordered(0, b.action.get())' check_packs 'forget preceding action'
caller_mutant vb_storage/src/executor/packed.rs 'packed.base.admission_policy == policy,' 'true,' checked_envelope 'forget requested policy'
kernel_mutant submission_policy vb_storage/src/submission_policy.rs '    required == granted' '    required <= granted' 'permit unrequested grants'
kernel_mutant submission_policy vb_storage/src/submission_policy.rs '    } else if relaxed {' '    } else if !relaxed {' 'skip strict version gate'
caller_mutant vb_storage/src/inputs/submission.rs 'exact_grants(self.artifact.required_capabilities.len(), 0)' 'exact_grants(0, 0)' validate_policy 'allow required capabilities without a catalog'
caller_mutant vb_storage/src/inputs/submission.rs 'requirement(known, policy == RuntimePolicy::Relaxed)' 'requirement(known, true)' validate_policy_requirements 'pretend strict is relaxed'
caller_mutant vb_storage/src/inputs/submission/catalog.rs 'exact_grants(unique_required, granted.len())' 'exact_grants(required.len(), granted.len())' validate_capability_grants 'recount duplicate capabilities'
kernel_mutant row_binding vb_storage/src/row_binding.rs '    identity && content' '    identity || content' 'accept unrelated intact rows'
caller_mutant vb_storage/src/blobs.rs 'record.digest == requested_digest;' 'true;' validate_blob_read 'skip stored blob digest'
caller_mutant vb_storage/src/journal/source.rs 'record.digest.as_bytes() == expected;' 'true;' validate_workflow_source_read 'skip source digest'
caller_mutant vb_storage/src/journal/source.rs 'record.digest.as_bytes() == requested_digest.as_bytes();' 'true;' validate_compiled_ir_read 'skip IR key'
caller_mutant vb_storage/src/inputs/submission.rs 'bound(inputs.is_ok(), policy)' 'bound(inputs.is_ok(), true)' validate_workflow_binding 'ignore policy digest'
caller_mutant vb_runtime/src/journal/chunk_002b.rs 'let attempt = timer.failed_ticket.run_attempt;' 'let attempt = 1;' retry_timer_event 'discard failed attempt'
caller_mutant vb_runtime/src/journal/chunk_002c.rs 'StorageEventFamily::Run => Self::run_storage_event' 'StorageEventFamily::Run => Self::boundary_storage_event' storage_event 'misroute run journal family'
caller_mutant vb_storage/src/events/wire_legacy_current.rs 'LegacyEventCategory::Action => action::from_legacy(event)' 'LegacyEventCategory::Action => run::from_legacy(event)' into_current_by_category 'send legacy action to run decoder'
caller_mutant vb_storage/src/codec/payload.rs 'hash(payload).as_bytes() == expected' 'hash(payload).as_bytes() != expected' check_digest 'invert payload digest'
caller_mutant vb_storage/src/codec/validation.rs 'CompatibilityClass::ForwardCompatible => Ok(())' 'CompatibilityClass::ForwardCompatible => Err(JournalError::SequenceOverflow)' validate_schema_version 'refuse forward compatible versions'
caller_mutant vb_storage/src/events/wire_legacy_defaults.rs 'extra: None,' 'extra: Some(Vec::new()),' into_current 'fabricate legacy extra'
caller_mutant vb_storage/src/executor/packed.rs 'verification::verify_expected_bindings(artifact, &expected)?;' 'let _ = expected;' verify_artifact 'bypass prepared bindings'
caller_mutant vb_storage/src/executor/packed.rs 'packed.packs.get(index)' 'packed.packs.first()' pack_for 'always return first pack'
caller_mutant vb_storage/src/inputs/owned/record.rs 'if !bundle.matches_workflow(workflow)' 'if false' new 'ignore bundle projection'
caller_mutant vb_storage/src/inputs/owned/retained.rs 'Some(RecordKind::RunInputs) => scalar_for_recovery' 'Some(RecordKind::Blob) => scalar_for_recovery' decode_for_recovery 'decode blob as scalar'
caller_mutant vb_storage/src/inputs/owned/retained.rs 'Some(RetainedRunInputs::Owned(record)) => Ok(Some(record))' 'Some(RetainedRunInputs::Owned(record)) => Ok(None)' owned_run_inputs 'drop retained owned row'
caller_mutant vb_storage/src/inputs/submission.rs 'self.inputs.stage(batch)?;' 'let _ = batch;' stage 'omit staged inputs'
caller_mutant vb_storage/src/inputs/submission.rs 'match self.budget {' 'match None {' admission_event 'drop admission budget'
caller_mutant vb_storage/src/inputs/submission/catalog.rs 'ArtifactEvidence::Unverified => RuntimePolicy::Strict' 'ArtifactEvidence::Unverified => RuntimePolicy::Relaxed' artifact_policy 'relax unverified evidence'
caller_mutant vb_storage/src/journal/replay.rs 'Some(snapshot) => crate::codec::next_seq(snapshot.seq)?' 'Some(snapshot) => snapshot.seq' replay_tail_in 'repeat snapshot row'
caller_mutant vb_storage/src/queue/writer.rs 'if !event.has_valid_attempt() {' 'if false {' check_event_payload_size 'accept a zero attempt in the queue'
caller_mutant vb_storage/src/inputs/owned/record.rs 'RecordKind::RunOwnedInputs,' 'RecordKind::RunInputs,' validate_encoded_size 'measure owned inputs as scalar'
caller_mutant vb_storage/src/executor/receipt.rs 'postcard::to_allocvec(&Invocation::from(ticket))' 'postcard::to_allocvec(&ticket)' receipt_key 'include retry state in receipt key'
caller_mutant vb_storage/src/executor/receipt.rs 'key: ticket.idempotency_key,' 'key: 0,' from 'discard invocation idempotency'
kernel_mutant admission_binding vb_storage/src/inputs/admission_binding.rs '    record == admitted && same_artifact && same_input' '    record == admitted && same_input' 'same run and input but wrong artifact'
kernel_mutant index_identity vb_storage/src/index_identity.rs '    if !same_owner(owner, run) {' '    if !same_owner(owner, run) && same_field(actual, expected) {' 'report field mismatch ahead of wrong owner'
caller_mutant vb_storage/src/inputs/submission.rs 'let inputs = self.inputs.validate_workflow(workflow);' 'let inputs = Ok::<(), JournalError>(());' validate_workflow_binding 'let matching policy mask invalid inputs'
kernel_mutant magic_owner vb_storage/src/magic_owner.rs 'expected == magic' 'expected != magic' 'invert magic ownership'
kernel_mutant magic_owner vb_storage/src/magic_owner.rs 'None => false' 'None => true' 'accept unclassified kinds'
caller_mutant vb_storage/src/records/kind_magic.rs 'Self::Blob => Some(crate::constants::MAGIC_BLOB)' 'Self::Blob => Some(crate::constants::MAGIC_SNAPSHOT)' belongs_to_magic 'alias blob to snapshot'
caller_mutant vb_storage/src/codec/validation.rs 'record_kind.belongs_to_magic(magic)' 'true' validate_kind_family 'skip family validation'
caller_mutant vb_storage/src/journal/admission.rs 'artifact.verification.digest == record.digest,' 'true,' verify_compiled_ir_record_digest 'ignore verification digest'
caller_mutant vb_storage/src/journal/source.rs 'workflow.is_none_or(|wanted| artifact.source_digest == wanted),' 'true,' bound_artifact 'look up any source'
caller_mutant vb_storage/src/journal/source.rs 'newer(held.1.get(),' 'newer(0,' newest_artifact 'forget held sequence'
caller_mutant vb_storage/src/index_records.rs 'u64::from(record.state)' '0' read_status 'forget the stored status'
caller_mutant vb_storage/src/index_records.rs 'u64::from(record.workflow_id.get())' '0' read_workflow 'forget the stored workflow'
caller_mutant vb_storage/src/index_records.rs 'u64::from(record.action_id.get())' '0' read_action 'forget the stored action'
caller_mutant vb_storage/src/headers.rs 'run.get(), envelope.sequence, run.get()' 'run.get(), run.get(), run.get()' validate_run_header_read 'ignore header sequence'
caller_mutant vb_storage/src/inputs/mod.rs 'same_owner(record.run.get(), run.get())' 'same_owner(run.get(), run.get())' run_inputs 'foreign scalar record passes'
caller_mutant vb_core/src/workflow/forward_edges.rs "progress::advances(ci, target.as_usize())" "progress::advances(0, target.as_usize())" validate_forward_target "nonzero backwards jump passes"
caller_mutant vb_core/src/workflow/loop_regions/pairing.rs "first.control.get()," "first.body.get()," disjoint_or_nested "first loop has no span"
caller_mutant vb_core/src/workflow/loop_regions.rs "self.control.get(), step.get()" "self.done.get(), step.get()" contains "include done in loop"
caller_mutant vb_core/src/budget.rs \
    '        budget.max_step_budget_per_tick,' '        1,' validate_step_ceilings 'ignores step count'
caller_mutant vb_core/src/budget/compute.rs \
    'graph_domain::in_range(entry.as_usize(), node_count)' 'graph_domain::in_range(0, node_count)' compute_budget_local 'skip entry check'
caller_mutant vb_core/src/budget/concurrent/header.rs \
    'lane_bounds::nonempty(branches.len())' 'lane_bounds::nonempty(1)' validate_new_start 'empty group admitted'
caller_mutant vb_core/src/budget/concurrent/compose.rs \
    'loop_width::passes(iterations)' 'loop_width::passes(1)' composed 'forget repeated body'
caller_mutant vb_core/src/manual_gate/binding.rs \
    'self.is_zero_digest(self.policy_digest)' 'false' is_valid 'skip policy digest'
caller_mutant vb_core/src/manual_gate/approver.rs \
    'self.value.trim().len(),' 'self.value.len(),' is_valid 'padded identifier accepted'
caller_mutant vb_core/src/manual_gate/approver.rs \
    'let name = name.trim().to_owned();' 'let name = name.to_owned();' new 'role constructor retains padding'
caller_mutant vb_runtime/src/manual_gate/replay.rs \
    '&& !verify_receipt(receipt, &existing.gate)?' '&& verify_receipt(receipt, &existing.gate)?' apply_recovery_decision 'receipt rejection inverted during recovery'
caller_mutant vb_runtime/src/manual_gate/replay.rs \
    'evidence_shown: record.evidence_shown,' 'evidence_shown: true,' authorize_recovered_decision 'assume evidence shown'
caller_mutant vb_runtime/src/manual_gate/replay.rs \
    'if record.outcome == GateOutcome::Escalated {' 'if record.outcome == GateOutcome::Denied {' authorize_record 'deny treated as timeout'
caller_mutant vb_runtime/src/manual_gate/recovery_authorization.rs \
    'kind: recovery_authorization_kind(decision),' 'kind: input.kind,' authorize_recovered 'trust provisional role-only kind'
caller_mutant vb_core/src/manual_gate/bound.rs \
    'self.operator_trust.is_some(),' 'true,' is_structurally_valid 'missing trust accepted'
caller_mutant vb_runtime/src/manual_gate/bound_open.rs \
    'record.opening_seq.get() == opening_seq' 'true' decision_matches_opening 'wrong opening accepted'
caller_mutant vb_runtime/src/manual_gate/evaluate.rs \
    'participants::check(gate, approver, requester)' 'participants::check(gate, approver, true)' check_participants 'ignore requester'
caller_mutant vb_runtime/src/manual_gate/receipt.rs \
    'receipt.run == gate.run' 'true' verify_receipt 'do not compare run'
caller_mutant vb_runtime/src/admission.rs \
    'requires_artifact(policy)? && !store.compiled_ir_exists(digest)' 'requires_artifact(policy)? && false' admit_run_with_budget_policy 'missing artifact admitted'
caller_mutant vb_runtime/src/policy.rs \
    'self.emergency_deny_active,' 'false,' evaluate_layer 'disable emergency'
caller_mutant vb_storage/src/admission/payload_tag.rs \
    'held.patch == CURRENT_IR_VERSION.patch' 'true' classify_accepted_artifact 'ignore patch'
caller_mutant vb_storage/src/admission/verification.rs \
    'actual.ir == expected.ir' 'true' verify_expected_bindings 'ignore compiled bytes'
caller_mutant vb_core/src/manual_gate/record.rs \
    'self.escalation_policy_digest == gate.escalation_policy_digest' 'true' matches_gate 'wrong escalation policy accepted'
caller_mutant vb_core/src/budget/concurrent/metrics.rs \
    'choice_peak::peak(self.steps, other.steps)' 'choice_peak::peak(self.steps, 0)' maximum 'ignore later branch'
caller_mutant vb_runtime/src/primitives/reduce.rs 'has_item(seed.cursor, source.len())' \
    'has_item(0, source.len())' prepare_reduce_advance 'reduce restarts at zero'
caller_mutant vb_runtime/src/engine/execute/handlers_concurrent/fixed.rs 'fits(completed, branch_count)' \
    'fits(completed, completed)' group_progress 'unchecked group cursor'
caller_mutant vb_runtime/src/engine/drive/transitions.rs 'backedge(run.pc().get(), body.get(), step.pc.get())' \
    'backedge(body.get(), body.get(), step.pc.get())' owned_continuation_rearm 'foreign backedge resets the body'
caller_mutant vb_runtime/src/engine/drive/reduce_evidence.rs 'emit(slot.is_some(), earlier_has)' \
    'emit(slot.is_some(), false)' emit_distinct 'duplicate slot recorded'
caller_mutant vb_core/src/engine/step/action_lifecycle/validation.rs 'payload(actual_len, max_output_bytes)' \
    'payload(actual_len, actual_len)' validate_payload_limit 'payload cap bypassed'
caller_mutant vb_runtime/src/action.rs 'input_fits(actual_bytes, contract.max_input_bytes)' \
    'input_fits(actual_bytes, actual_bytes)' validate_input_bytes 'self-authorized input length'
caller_mutant vb_core/src/value_store/transport/cursor.rs 'within(count, limit)' \
    'within(count, count)' length 'wire length bypass'
caller_mutant vb_core/src/engine/step/action_lifecycle/validation.rs 'permitted(ticket.attempt, ticket.capacity)' \
    'permitted(ticket.attempt, ticket.attempt)' validate_ticket_shape 'ticket grants its own capacity'
caller_mutant vb_core/src/action/name.rs 'bounded(self.0.len(), MAX_ACTION_NAME_LENGTH)' \
    'bounded(self.0.trim().len(), MAX_ACTION_NAME_LENGTH)' validate_stored 'stored name length trimmed'
caller_mutant vb_runtime/src/primitives/together.rs 'has_previous(branch.get())' \
    'has_previous(0)' together_branch 'forget earlier results'
caller_mutant vb_core/src/engine/expr_eval/stack.rs 'room(self.len, self.capacity)' \
    'room(0, self.capacity)' push_tainted 'unchecked operand index'
caller_mutant vb_core/src/engine/choose.rs 'selected(*take, branch.target.get())' \
    'selected(!*take, branch.target.get())' choose_slot_branch_target 'branch condition inverted'
caller_mutant vb_runtime/src/engine/execute/handlers_concurrent/lanes.rs 'owns(end_owner.get(), owner.get())' \
    'owns(owner.get(), owner.get())' run_lane_steps 'foreign lane end accepted'
caller_mutant vb_runtime/src/engine/execute/handlers_suspend.rs 'contracted(ctx.contracts.len())' \
    'contracted(0)' execute_context_action 'contracts ignored'
caller_mutant vb_core/src/action/validation.rs 'derive(at_least_once, secret, derived)' \
    'derive(false, secret, derived)' propagate_action_taint 'external action leaves raw secret'
caller_mutant vb_core/src/frame/parts/impl_003_slots_taints.rs 'classify(initialized, marker.is_some())' \
    'classify(initialized, false)' read_taint_cell 'ignore live markers'
caller_mutant vb_core/src/value_store/transport/cursor.rs 'accepted(u64::from_le_bytes(bytes))' \
    'accepted(u64::from_be_bytes(bytes))' value 'wrong endian float'
caller_mutant vb_core/src/engine/validate/nested_together.rs 'eligible(idx, stop_idx, parts.nodes.len())' \
    'eligible(idx, idx, parts.nodes.len())' visit_together_node 'walk never visits a start'
caller_mutant vb_core/src/engine/validate/nested_together.rs 'endpoints(entry_idx, join.as_usize(), parts.nodes.len())' \
    'endpoints(entry_idx, entry_idx, parts.nodes.len())' find_nested_together_in_branch 'ignore join bounds'
caller_mutant vb_core/src/engine/validate/nested_together.rs 'inner(step.get(), outer.get(), together_set.contains(&step))' \
    'inner(step.get(), step.get(), together_set.contains(&step))' visit_together_node 'every start looks like the owner'
caller_mutant vb_core/src/engine/validate/nested_together.rs 'control_successors_parts(parts, step)' \
    'control_successors_parts(parts, outer)' visit_together_node 'walk only the outer successors'
caller_mutant vb_core/src/workflow/plan_successors.rs 'targets.extend(node.routing.error.handler());' \
    'targets.extend(node.routing.next.step());' push_node_successors 'miss nesting reached through a handler'
caller_mutant vb_core/src/workflow/plan_successors.rs 'push_node_successors(owner_node, &mut targets);' \
    'push_node_successors(node, &mut targets);' control_successors_parts 'omit lane owner successors'
caller_mutant vb_runtime/src/primitives/collect/states.rs 'transport_guard::clear(self.entries.is_empty(), self.lineages.is_empty())' \
    'transport_guard::clear(self.entries.is_empty(), true)' transport_tables_empty 'ignore retained lineage'
caller_mutant vb_runtime/src/primitives/collect/states.rs 'same_page(state.current_page.get(), observed_page.get())' 'same_page(observed_page.get(), observed_page.get())' require_current_page 'page identity ignored'
caller_mutant vb_runtime/src/primitives/collect/helpers.rs 'page_kernel::stable(source_len, state.item_count)' 'page_kernel::stable(source_len, source_len)' validate_collect_state 'source length drift ignored'
caller_mutant vb_runtime/src/shard/impl_parts/chunk_001/resource_ledger.rs \
    'self.ledger.aggregate_capacity.is_some(),' 'self.ledger.aggregate_capacity.is_none(),' \
    handle_missing_budget 'invert configured capacity at missing-budget gate'
caller_mutant vb_runtime/src/shard/impl_parts/chunk_001/resource_ledger.rs \
    'if !crate::shard::handle_missing_budget_kernel::handle_missing_budget(' \
    'if crate::shard::handle_missing_budget_kernel::handle_missing_budget(' \
    handle_missing_budget 'accept missing budget when capacity is configured'
caller_mutant vb_runtime/src/shard/impl_parts/chunk_001/dispatch_delivery.rs \
    'settle(result.is_err(), refusal, before, after, ended)' 'settle(result.is_err(), true, before, before, ended)' \
    settle_delivery 'every torn refusal is called clean'
caller_mutant vb_ipc/src/server/reactor.rs 'Ok(step == AcceptStep::Continue)' \
    'Ok(step != AcceptStep::Stop)' accept_step 'a refused accept is tried without end'
caller_mutant velvet_ballistics/src/ipc_serve/startup.rs 'let result = self.try_recover(stored, &mut report.checkpoints);' \
    'let result = self.try_recover(stored, &mut report.checkpoints).or(Ok(()));' recover_one 'a run that cannot start is called started'
caller_mutant vb_runtime/src/recovery/full/frame_counters.rs 'parallel_ledger::after(self.parallel, lanes)?' \
    'parallel_ledger::after(0, lanes)?' observe_group 'recovery forgets the open lanes'
caller_mutant vb_runtime/src/manual_gate/evaluate.rs 'authorize(authorization_input(gate, requester, input))' \
    'authorize(authorization_input(gate, requester, input)).or(Ok(()))' authorize_decision 'a gate refusal is discarded'
caller_mutant vb_core/src/frame/lane_handled_rearm.rs 'match lane_rearm(state, handled) {' \
    'match lane_rearm(state, true) {' lane_decision 'every failure counts as handled'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_001/resume.rs 'self.has_live_suspension(run),' 'false,' \
    handle_resume 'a live suspension is driven again'
caller_mutant vb_storage/src/journal/startup_discovery.rs 'self.damage.is_some(),' 'false,' \
    describe 'damaged rows are not reported to the verdict'
caller_mutant vb_core/src/workflow/plan_successors.rs 'next.get(), successor_found)' 'next.get(), true)' \
    plan_step_transition_allowed 'replay accepts any jump'
caller_mutant vb_runtime/src/primitives/together.rs 'run.sub_parallel_in_flight(count)?;' \
    'run.sub_parallel_in_flight(0)?;' together_join 'completed lanes never release capacity'
caller_mutant vb_runtime/src/runtime/home.rs 'hash.checked_rem(count)' \
    'hash.checked_rem(1)' home_index 'the home calculation always chooses shard zero'
caller_mutant vb_runtime/src/runtime/shutdown_shard.rs 'home::home_index(run.get(), self.shard_count)' \
    'home::home_index(0, self.shard_count)' shard_index 'the routing caller discards the run identifier'
caller_mutant vb_runtime/src/runtime/shutdown_shard.rs 'return Ok(shard);' \
    'return Err(RuntimeError::RunNotFound);' shard_for_run 'reads reject the home owner'
caller_mutant vb_runtime/src/runtime/shutdown_shard.rs '*idx != home_index && shard.has_or_had_run(run)' \
    '*idx != home_index' shard_for_run 'reads choose a non-owner after migration'
caller_mutant vb_runtime/src/runtime/shutdown_shard.rs $'let home_index = self.shard_index(run);\n        let owner_index = {' \
    $'let home_index = 0;\n        let owner_index = {' shard_for_run_mut 'writes discard the calculated home'
caller_mutant vb_runtime/src/runtime/shutdown_shard.rs $'            }\n        };\n        self.shards\n            .get_mut(owner_index)' \
    $'            }\n        };\n        self.shards\n            .get_mut(0)' shard_for_run_mut 'writes ignore the selected owner'
caller_mutant vb_core/src/value_store/insert.rs 'self.symbols.push(value);' \
    'self.symbols.push(Box::from("x"));' insert_symbol 'the arena stores the wrong symbol'
caller_mutant vb_core/src/value_store.rs 'arena_cap::has_room(self.total_arena_count(), self.max_arena_entries)' \
    'arena_cap::has_room(0, self.max_arena_entries)' check_arena_cap 'the store counts no entry'
caller_mutant vb_storage/src/journal/replay.rs 'Some(crate::codec::next_seq(expected_seq)?)' 'Some(event.seq())' \
    validate_replay_sequence 'replay expects the same number twice'
caller_mutant vb_storage/src/admission.rs 'contract.idempotency == Idempotency::IdempotentExternal' \
    'contract.idempotency != Idempotency::DeterministicPure' is_contract_idempotency_accepted 'at-least-once actions are called harmless'
caller_mutant vb_storage/src/recovery/types/cannot_resume.rs 'Some(class) => priority_reason(class)' \
    'Some(_) => "resumable"' unsupported_reason 'a refused run is called resumable'
caller_mutant vb_runtime/src/admission/parts/chunk_005_admit_core.rs 'artifact.verification.digest == artifact.digest,' \
    'true,' verify_admission_digest 'the stored proof is not compared'
caller_mutant vb_runtime/src/admission/parts/chunk_005_admit_core.rs 'EventSeq::ZERO,' \
    'EventSeq::new(1),' admit_artifact_run 'default admission changes the certificate floor'
caller_mutant vb_runtime/src/admission/parts/chunk_005_admit_core.rs 'validate_accepted_artifact_envelope(store, &artifact).map_err(map_artifact_envelope_error)?;' \
    'let _ = validate_accepted_artifact_envelope(store, &artifact);' load_admission_artifact 'a mismatching envelope reaches admission'
caller_mutant vb_runtime/src/admission/parts/chunk_005_admit_core.rs 'verify_stored_artifact(store, &artifact, Some(policy))' \
    'verify_stored_artifact(store, &artifact, None)' load_admission_artifact 'stored proof ignores runtime policy'
caller_mutant vb_runtime/src/admission/parts/chunk_005_admit_core.rs 'verify_certificate_floor(&artifact, artifact_digest, required_at_least)?;' \
    'let _ = verify_certificate_floor(&artifact, artifact_digest, required_at_least);' admit_strict_artifact_run 'a stale certificate is admitted'
caller_mutant vb_storage/src/recovery/retry_authority.rs 'event, self.failed.contains(&key)' 'event, true' \
    observe_new_invocation 'treat a completed ticket as a failed redrive'
caller_mutant vb_storage/src/recovery/retry_authority.rs 'old, same_payload, failed)' 'old, true, failed)' \
    continues_schedule 'operator reset skips ABI and payload identity'
caller_mutant vb_storage/src/recovery/complete_scalar/action_retry/authority.rs 'self.run_attempt(), ticket, *attempt, *call' 'ticket.run_attempt, ticket, *attempt, *call' \
    is_operator_redrive 'let a ticket authorize its own epoch'
caller_mutant vb_storage/src/recovery/retry_authority.rs 'same_ticket: *ticket == previous,' 'same_ticket: true,' \
    row 'any completion ends the invocation'
caller_mutant vb_storage/src/recovery/retry_authority.rs 'following < max' 'following <= max' \
    repeat_continues 'allow another invocation after repeat exhaustion'
caller_mutant vb_storage/src/recovery/retry_authority.rs '*step != control' 'false' \
    repeat_continues 'accept an unrelated start as the repeat check'
caller_mutant vb_compile/src/mod_compile_lowering/canonical_branch_body.rs \
    'result = body_values::keep_last(result, candidate);' 'result = body_values::keep_last(None, candidate);' \
    emit_typed_body_inner 'a body forgets its earlier value'

caller_mutant vb_storage/src/recovery/types/replay.rs 'action_record_kernel::complete(schedule, completion, resolved)' \
    'action_record_kernel::complete(schedule, completion, false)' mark_completed_envelope_effect 'a finished action completes again'
caller_mutant vb_core/src/frame/parts/impl_001_construct.rs '            self.slot_count,
        );' '            slot_count,
        );' reinitialize 'a frame is reused with another number of slots'
caller_mutant vb_storage/src/journal/core.rs 'push_limit::push(0, max_events)' 'push_limit::push(1, max_events)' \
    new 'a single-row replay has no usable limit'
caller_mutant vb_storage/src/journal/replay.rs 'push_limit::push(current_len, limit.max_events())' \
    'push_limit::push(0, limit.max_events())' classify_replay_push_len 'the replay limit never counts'
caller_mutant vb_storage/src/batch/append_event.rs 'stage_guard::grow(self.staged_bytes,' \
    'stage_guard::grow(0,' staged_bytes_with 'a batch forgets what it holds'
caller_mutant vb_storage/src/batch/append_event.rs 'let next_staged_bytes = self.staged_bytes_with(encoded_len)?;' \
    'let next_staged_bytes = self.staged_bytes_with(if event.is_terminal() { 0 } else { encoded_len })?;' \
    append_event 'terminal rows delete checkpoints without paying for the failure event'

caller_mutant vb_core/src/frame/handled_failure_rearm.rs 'let mut current = failed;' 'return Ok(true); let mut current = failed;' \
    recovered_by_handler 'rearm accepts before inspecting handler'
caller_mutant vb_ipc/src/server/reactor.rs 'connection_policy::room(self.clients.len(), fresh, MAX_CLIENTS)' \
    'connection_policy::room(self.clients.len(), fresh, usize::MAX)' room 'connections are not limited'
caller_mutant vb_runtime/src/shard/impl_parts/chunk_001/tick_drive.rs 'passed_after(self.control.passed, waiting, class)' \
    'passed_after(Passed::default(), waiting, class)' tick_inner 'waiting work is never counted'
caller_mutant vb_runtime/src/engine/drive/loop_step.rs 'drive.evidence.tick_row_limit(),' 'usize::MAX,' \
    run_drive_loop 'a tick ignores the journal room'
caller_mutant vb_runtime/src/shard/value_reservation.rs 'within(self.reserved, bytes, self.limit)' \
    'within(0, bytes, self.limit)' admit 'value memory of other runs is forgotten'
caller_mutant vb_runtime/src/shard/fencing.rs 'restored_counter(self.next, token)' 'restored_counter(token, token)' \
    restore 'recovery forgets a higher fence'

caller_mutant vb_runtime/src/quota.rs 'checks::require_limit(max_tenant, tenant_limit, checks::TENANT)?;' '' \
    set_limits 'a tenant keeps more than its new limit'
caller_mutant vb_runtime/src/shard/helpers/action.rs 'AttemptVerdict::Unknown => Err(RuntimeError::InvalidActionCompletion)' \
    'AttemptVerdict::Unknown => Ok(())' validate_ticket_attempt 'a result of an attempt that never started is taken'
caller_mutant vb_storage/src/queue/writer.rs 'pending_room::hold(pending_bytes, record_bytes, max_pending_bytes)' 'pending_room::hold(0, record_bytes, max_pending_bytes)' \
    reserve_pending_bytes 'forget previously queued bytes'
caller_mutant vb_storage/src/queue/writer/flush.rs 'pending_room::retire(state.pending_bytes, retired_bytes)' 'pending_room::retire(state.pending_bytes, 0)' \
    pending_bytes_after_retirement 'durable bytes stay pending'
caller_mutant vb_storage/src/queue/writer/group.rs 'super::require_places(state.pending.len(), event_count.get(), self.capacity)?;' \
    'super::require_places(state.pending.len(), 1, self.capacity)?;' checked_batch_bytes 'a group counts as one entry'
caller_mutant vb_runtime/src/manual_gate/bound_open.rs 'Moment::InTime | Moment::BeforeOpen => Err(GateError::NotTimedOut)' \
    'Moment::InTime | Moment::BeforeOpen => Ok(())' check_escalation_window 'a gate times out before its deadline'
caller_mutant vb_runtime/src/engine/retry_math.rs 'backoff::tries(cursor.attempt, cursor.remaining, self.max_attempts)' \
    'backoff::tries(cursor.attempt, cursor.remaining, u16::MAX)' validate_cursor 'a cursor ignores the policy limit'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_helpers.rs 'sequence.map(vb_storage::EventSeq::get),' 'None,' \
    record_timer_ask_boundary 'drop a present ask boundary before the verified decision'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_helpers.rs 'state.frame.pc(), boundary_seq);' 'state.frame.pc(), vb_storage::EventSeq::ZERO);' \
    record_timer_ask_boundary 'record a different sequence after the verified decision'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/journal_bytes.rs 'budget.map(|budget| budget.max_journal_bytes_total),' 'None,' \
    journal_bytes_exceeds_budget 'no run has a journal budget'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/drive_budgets_counts.rs \
    'require_retries_within(*attempts, limit)?;' 'require_retries_within(1, limit)?;' check_retry_budget 'treat all prior attempts as a redrive reset'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/drive_budgets_counts.rs \
    'require_retries_within(ticket.attempt, limit)?;' 'require_retries_within(1, limit)?;' check_retry_budget 'ignore the issued ticket attempt'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/drive_budgets.rs 'if crate::shard::run_limits::within(used, limit) {' \
    'if crate::shard::run_limits::within(0, limit) {' require_within 'nothing counts against a budget'
caller_mutant vb_runtime/src/shard/types/migration/index_plan.rs 'merge_kernel::queues_fit(target_len, source_len, target_capacity)' \
    'merge_kernel::queues_fit(0, source_len, target_capacity)' check_migration_queue_capacity 'the target queue counts as empty'
caller_mutant vb_storage/src/recovery/hydrate/validate.rs 'TailRow::Next => prev_seq = actual_seq,' 'TailRow::Next => {}' \
    validate_tail_events_after_snapshot 'the tail does not move on'
caller_mutant vb_core/src/budget/lifetime.rs 'deadline_millis: deadline,' 'deadline_millis: u64::MAX,' \
    try_new 'a run has no deadline'
caller_mutant vb_runtime/src/shard/types/command_queue_quota.rs 'let recorded = self.admitted.get(&run).copied();' \
    'let recorded = None;' effective_limit 'the recorded queue depth of a run is forgotten'
caller_mutant vb_runtime/src/runtime/recovery_product/attempts.rs 'JournalEvent::ActionFailedEvent { .. } => AttemptRow::Carries(None),' \
    'JournalEvent::ActionFailedEvent { attempt, .. } => AttemptRow::Failed(*attempt),' attempt_row 'a failed action grants a run attempt'
caller_mutant vb_runtime/src/shard/types/timer_generations.rs 'self.run_aggregate.generation_limit = limit;' \
    'self.run_aggregate.generation_limit = u64::MAX;' partition_timer_generations 'a shard issues generations of the next one'
caller_mutant vb_runtime/src/runtime/retry_recovery/validation/retry_tail.rs 'if *ticket == next => {' \
    'if ticket.step == next.step => {' tail_row 'a foreign ticket ends the retry tail'
caller_mutant vb_storage/src/journal/append.rs 'if !append_baseline::may_append(seq.get(), baseline) {' \
    'if !append_baseline::may_append(u64::MAX, baseline) {' check_append_baseline 'the baseline of a trimmed run is not checked'
caller_mutant vb_storage/src/recovery/replay/attempt.rs '    attempt_kernel::is_stale(attempt, max_attempt)' \
    '    attempt_kernel::is_stale(attempt, 0)' replay_attempt_is_stale 'rows of an old attempt take effect'
caller_mutant vb_runtime/src/primitives/collect/helpers.rs '.and_then(|end| items.get(start..end))' \
    '.and_then(|end| items.get(0..end))' copy_page_range 'a page starts at the first item again'
caller_mutant vb_runtime/src/recovery/accounting/origin.rs '(event.run_id() == self.run).then(|| event.seq().get())' \
    'Some(event.seq().get())' accept 'the budget origin of another run counts'
caller_mutant vb_runtime/src/shard/helpers/timer.rs 'Ok(vb_core::StepState::Asking) => Pause::Asking,' \
    'Ok(_) => Pause::Asking,' pause_at 'an answered question stays open'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_001/submit_phases.rs 'run_table::has_room(shard.active_run_count(), shard.max_active_runs)' \
    'run_table::has_room(0, shard.max_active_runs)' validate_capacity 'a full shard admits a run'
caller_mutant vb_runtime/src/shard/fencing.rs 'fencing_kernel::may_act(self.current.get(&run).copied(), token)' \
    'fencing_kernel::may_act(None, token)' accepts 'no fence is compared'
caller_mutant vb_runtime/src/recovery/full/product.rs 'self.restored_store.is_some(),' 'false,' materialize_source_store 'hide the retained store'
caller_mutant vb_runtime/src/recovery/full/product.rs 'self.retry_checkpoint.is_some(),' 'false,' materialize_source_store 'hide the retry checkpoint'
caller_mutant vb_runtime/src/recovery/full/product.rs 'with_max_slots(workflow.resource_contract().max_slots)' 'with_max_slots(0)' materialize_source_store 'discard admitted capacity'
caller_mutant vb_runtime/src/recovery/full/product.rs 'seed_source_symbols(metadata, &mut store)?;' 'seed_source_symbols(metadata, &mut store.clone())?;' materialize_source_store 'seed a discarded copy'
caller_mutant vb_runtime/src/runtime/recovery_product.rs 'resumable.materialize_source_store(&recovered.workflow)?;' 'let _ = resumable;' product_from_evidence 'bypass source materialization after classification'
caller_mutant vb_runtime/src/runtime/checkpoint_startup.rs 'digest == Some(image.digest)' 'true' checked_candidate 'trust the image digest'
caller_mutant vb_runtime/src/runtime/checkpoint_startup.rs 'cuts(rows, entries).into_iter().rev()' 'cuts(rows, entries).into_iter()' select_checkpoint 'try the oldest first'
caller_mutant vb_runtime/src/runtime/checkpoint_startup.rs 'shadow, candidate.is_some()' 'false, candidate.is_some()' recover_stored_product_with_checkpoint 'ignore shadow mode'
caller_mutant vb_runtime/src/runtime/checkpoint_startup.rs 'matches!(attempt, Ok(Err(_)))' 'true' recover_stored_run_with_checkpoint 'retry after successful install'
caller_mutant vb_runtime/src/runtime/checkpoint_startup.rs 'shard.forget_refused_run(run)?;' 'let _ = shard.forget_refused_run(run);' install_stored_product 'ignore a failed cleanup'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events.rs 'event.run_id() == self.run_id' 'true' \
    validate_sequence 'allow another run into scalar replay'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events.rs 'prefix_barrier::after_row(self.admission_prefix_closed, header)' 'prefix_barrier::after_row(false, header)' \
    close_admission_prefix 'discard previous admission prefix state'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/events.rs 'self.validate_sequence(event)?;' 'self.previous_seq = Some(event.seq().get());' \
    apply_row 'skip the sequence barrier before dispatch'
caller_mutant vb_runtime/src/recovery/full/admission.rs 'admission.budget().is_some(),' 'true,' \
    validate_current_admission 'forget the recorded budget'
caller_mutant vb_runtime/src/recovery/full/admission.rs 'artifact.policy_digest == expected' 'artifact.policy_digest != expected' \
    validate_recovered_policy_digest 'reverse the artifact comparison'
caller_mutant vb_runtime/src/recovery/full/admission.rs 'Some(pin == artifact.policy_digest)' 'Some(true)' \
    validate_recovered_policy_pin 'trust any pin'
caller_mutant vb_storage/src/recovery/replay/core/full/terminal.rs '.rev()' '.skip(0)' \
    extract_terminal 'select the first matching ending'
caller_mutant vb_runtime/src/recovery/full/admission.rs 'budget_cover::judge(&limits(recorded), &limits(required))' \
    'budget_cover::judge(&limits(recorded), &limits(recorded))' validate_recorded_budget_limits 'the recorded budget is compared with itself'
caller_mutant vb_runtime/src/recovery/full/frame_counters.rs 'K::WaitEvent { timeout_slot, .. } if timeout_slot.slot().is_none() => Kind::OpenWait,' \
    '' kind_of 'a wait without a deadline is not counted on entry'
caller_mutant vb_runtime/src/recovery/full/action_failure_routing.rs 'fits: attempt == Some(*at),' \
    'fits: true,' handler_row 'a handler of another run attempt counts as begun'
caller_mutant vb_core/src/engine/action_failure_route.rs 'answers_for(candidate.get(), body.get(), failed.get())' \
    'answers_for(failed.get(), body.get(), failed.get())' wrapper_route 'any handler takes any failure'
caller_mutant vb_runtime/src/shard/fixed_timers.rs 'timer_table::take(&mut self.entries, entry, self.len)' \
    'timer_table::take(&mut self.entries, step, self.len)' remove 'the timer of another run goes'
caller_mutant vb_runtime/src/runtime/recovery_product/immediate_retry.rs 'run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
    }' 'run_attempt: 1,
        attempt: ticket.attempt,
    }' attempt_of 'a retry of another run attempt counts'
caller_mutant vb_runtime/src/runtime/retry_recovery/validation.rs '        .iter()
        .rev()
        .find(|event| {
            reschedule_kernel' '        .iter()
        .find(|event| {
            reschedule_kernel' failed_ticket_schedule 'the oldest schedule of the step is compared'
caller_mutant vb_storage/src/recovery/replay/core.rs 'let order = sequence::judge(event.run_id() == run, expected, seq);' \
    'let order = sequence::judge(event.run_id() == run, seq, seq);' number_behind 'a handed history may have gaps'
caller_mutant vb_storage/src/snapshots.rs 'sequence::judge(snapshot.run == run,' 'sequence::judge(true,' \
    validate_snapshot_read 'a snapshot belongs to another run'
caller_mutant vb_storage/src/snapshots.rs 'seq.get(), envelope.sequence, snapshot.seq.get()' 'seq.get(), seq.get(), snapshot.seq.get()' \
    validate_snapshot_read 'a snapshot ignores envelope sequence'
caller_mutant vb_storage/src/codec/mod.rs 'sequence::judge(event.run_id() == run, expected.get(), event.seq().get())' 'sequence::judge(true, expected.get(), event.seq().get())' \
    validate_replayed_event 'replay accepts a different run'
caller_mutant vb_storage/src/journal/replay.rs 'one_number(key_seq.get(), envelope_seq, event.seq().get())' \
    'one_number(key_seq.get(), key_seq.get(), event.seq().get())' validate_replay_key_sequence 'the envelope number is not compared'
caller_mutant vb_storage/src/inputs/submission.rs 'digest == self.inputs.artifact_digest(),' 'true,' \
    validate_identities 'input names another artifact'
caller_mutant vb_storage/src/inputs/submission.rs 'has_started(origin, now)' 'has_started(now, now)' \
    validate_submission_origin 'accept an origin in the future'
caller_mutant vb_storage/src/inputs/mod.rs '*input_digest == self.input_digest,' 'true,' \
    validate_admission 'scalar inputs ignore the admitted digest'
caller_mutant vb_storage/src/inputs/owned/record.rs '*digest == self.input_digest(),' 'true,' \
    validate_admission 'owned inputs ignore the admitted digest'
caller_mutant vb_storage/src/compat/decision.rs '(required.major, required.minor, required.patch),' '(held.major, required.minor, required.patch),' \
    classify 'major changes disappear'
caller_mutant vb_storage/src/compat/decision.rs 'CompatibilityClass::ReplayOnly => Transition::Replay,' 'CompatibilityClass::ReplayOnly => Transition::Same,' \
    authorize_live_effect 'replay becomes identical'
caller_mutant vb_storage/src/queue/writer/group.rs 'admission(events.is_empty(), inputs.is_some())' 'admission(events.is_empty(), false)' \
    validated_batch_count 'skip validating retained inputs'
caller_mutant vb_storage/src/queue/writer/group.rs 'batch_head(position)' 'batch_head(0)' \
    stage_batch 'every event takes the retained inputs'
caller_mutant vb_storage/src/queue/writer/group.rs 'group_at(position, event_count.get())' 'group_at(0, event_count.get())' \
    group_for_batch_position 'every member claims the whole batch'
caller_mutant vb_storage/src/snapshots.rs 'owns_key(key_run.get(), run.get())' 'owns_key(run.get(), run.get())' \
    decode_snapshot_seq 'accept foreign snapshot keys'
caller_mutant vb_storage/src/trimming/logic.rs 'trim_scope::owns_key(key_run.get(), run.get())' 'trim_scope::owns_key(run.get(), run.get())' \
    decode_event_seq_for_trim 'accept foreign event keys'
caller_mutant vb_storage/src/trimming/logic.rs 'cutoff.get(),' 'seq.get(),' \
    count_pre_snapshot_events 'ignore every earlier event'
caller_mutant vb_storage/src/journal/emergency_deny.rs 'Marker::Malformed => Err(JournalError::EmergencyDenyMarkerMalformed),' \
    'Marker::Malformed => Ok(EmergencyDenyState::Inactive),' emergency_deny_state 'a damaged marker is reported as off'
caller_mutant vb_storage/src/journal/artifact_acceptance.rs '    prepare_artifact(read_counter(journal)?, artifact)' \
    '    prepare_artifact(read_counter(journal).unwrap_or(0), artifact)' prepare_artifact_with_sequence 'a damaged counter starts again'
caller_mutant vb_runtime/src/shard/types/timer_generations.rs '        self.retired_generation = shared;' \
    '        let _ = shared;' retire_generation 'a removed timer leaves no trace'
caller_mutant vb_runtime/src/shard/lifecycle/retry_delay_checkpoint.rs 'journal_ledger::advance(scheduled, delay_ms)' \
    'journal_ledger::advance(scheduled, 0)' retry_timer_times 'a retry with a delay is due at once'
caller_mutant vb_core/src/frame/parts/impl_002_accessors.rs 'parallel_capacity::enter(self.parallel_in_flight, count, limit)' \
    'parallel_capacity::enter(0, count, limit)' parallel_with 'the lanes of the open blocks are forgotten'
caller_mutant vb_ipc/src/frame_types.rs 'frame_size::admitted(payload_len_usize, max_payload.get())' \
    'frame_size::admitted(payload_len_usize, usize::MAX)' decode 'a header may name any payload length'
caller_mutant vb_storage/src/recovery/complete_scalar/action_retry.rs 'Next::Decide => self.decide_failure(&failure, event),' \
    'Next::Decide => self.apply_settled_event(event),' apply_behind_failure 'an undecided failure is forgotten'
caller_mutant vb_runtime/src/recovery/readers/ending.rs 'E::AskTimedOutEvent { attempt, .. } => Row::Expired(*attempt),' \
    'E::AskTimedOutEvent { attempt, .. } => Row::Carries(Some(*attempt)),' ending_row 'an expired question does not end a run'
caller_mutant vb_runtime/src/recovery/readers/admission.rs 'admission_kernel::is_sole(self.admissions)' \
    'admission_kernel::is_sole(admission_kernel::one_more(Default::default()))' current 'any number of admissions passes'
caller_mutant vb_runtime/src/runtime/recovery_product/immediate_retry/failed_action.rs 'return Row::Bystander;' \
    'return Row::Other;' row 'a resume row hides the retry'
caller_mutant vb_runtime/src/recovery/full/pending/rows.rs 'same: before == Some(&Entry::Out(*ticket)),' 'same: true,' \
    reading 'every ticket is the one that is out'
caller_mutant vb_runtime/src/recovery/full/suspension_rows.rs 'schedule_kernel::still_counts(*names, seq)' \
    'schedule_kernel::still_counts(*names, u64::MAX)' drop_deadlines 'the deadline of the open wait is dropped'
caller_mutant vb_runtime/src/runtime/retry_recovery/timer_rows.rs 'JournalEvent::RetryCheckpoint { .. } => Row::Checkpoint,' \
    'JournalEvent::RetryCheckpoint { .. } => Row::Other,' tail_row 'an operator retry leaves the timer'
caller_mutant vb_runtime/src/recovery/full/frame_counters.rs 'if step == started' 'if step != started' \
    is_routed_handler_start 'any start counts as the handler'
caller_mutant vb_storage/src/recovery/complete_scalar/driver/image.rs 'outcome_owed: self.owed_outcome.is_some(),' \
    'outcome_owed: false,' loose 'an owed outcome is not reported'
caller_mutant vb_runtime/src/recovery/image.rs 'wide(MAX_IMAGE_BYTES),' 'u64::MAX,' body_end 'an image of any size is read'
caller_mutant vb_runtime/src/shard/lifecycle/timer_resolution.rs 'current_timer.matches_authority(generation, deadline, kind),' 'true,' \
    validate_timer_authority 'a late delivery fires the timer of today'
caller_mutant vb_runtime/src/shard/helpers/timer.rs 'followed: node.routing.next.step().is_some()' 'followed: true' \
    timed_step 'a wait with nothing after it is fired without end'
caller_mutant vb_runtime/src/shard/lifecycle/retry_delay.rs 'resolves_retry(armed, step.get(), timed_step(node))' \
    'resolves_retry(None, step.get(), timed_step(node))' resolving_retry_timer 'the end of a retry wait is not journaled'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_002_failure_preflight.rs \
    'route(retry.as_ref().map(|plan| plan.next_attempt), handler.is_some())' 'route(retry.as_ref().map(|plan| plan.next_attempt), true)' \
    preflight_action_failure 'a handler is claimed where there is none'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_001_preflight_completion.rs 'judge(output.encoded_len, actual, limits)' \
    'judge(output.encoded_len, output.encoded_len, limits)' encoded_completion_len 'the worker reports the length that is checked'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_001_preflight_completion.rs 'covers_taint(required, supplied)' \
    'covers_taint(supplied, supplied)' validate_completion_taint 'a result is taken under any label'
caller_mutant vb_runtime/src/runtime/retry_validation.rs 'head: events.last().map(|event| event.seq().get())' 'head: Some(at)' \
    checkpoint_record 'the journal head is not looked at'
caller_mutant vb_runtime/src/runtime/recovery_product/retried_run.rs 'failed: failure.map(|(_, _, attempt)| attempt),' 'failed: attempt.checked_sub(1),' \
    checkpoint_record 'a retry is read without the failure before it'
caller_mutant vb_runtime/src/shard/lifecycle/gate_submission_bound/decision.rs 'self.open_gates.contains_key(&gate),' 'false,' \
    open_bound_gate_for_decision 'a plain gate takes a bound answer'
caller_mutant vb_runtime/src/shard/lifecycle/gate_submission.rs 'self.pending_ask_authorities.contains_key(&run),' 'false,' \
    require_gate_may_open 'an open question is not seen'
caller_mutant vb_runtime/src/shard/lifecycle/gate_recovery.rs 'attempt: open.gate.binding.attempt' 'attempt: ticket.run_attempt' \
    all_guard 'a gate of an earlier attempt is opened again'
caller_mutant vb_runtime/src/shard/impl_parts/chunk_001/run_admission.rs 'ended: self.terminal_runs_contains(run),' 'ended: false,' \
    run_places 'the number of an ended run is taken again'
caller_mutant vb_runtime/src/shard/types/migration/queue_commit.rs 'source.migration.fully_staged,' 'true,' \
    check_migration_commit_start 'a half staged source is moved'
caller_mutant vb_runtime/src/shard/lifecycle/owned_activation/prefix/events.rs 'event_run == run' 'true' \
    read_row 'a row of another run is read as this one'
caller_mutant vb_runtime/src/runtime/registered_executor/gate_authority.rs 'is_only(first.is_some(), rows.next().is_some())' 'is_only(first.is_some(), false)' \
    only 'two approvals count as one'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_006.rs 'Some(RuntimeState::Running) => Phase::Unfinished,' '' \
    run_phase 'a run that was cut short is left standing'
caller_mutant vb_runtime/src/shard/helpers/retry.rs 'rule_of(node.retry.is_some(), followed_by_check)' 'rule_of(true, followed_by_check)' \
    rule_of_step 'every failure may be tried again'
caller_mutant vb_runtime/src/shard/impl_parts/chunk_003.rs 'is_usable(max_active_runs, usize::MAX)' 'is_usable(1, usize::MAX)' \
    validate_runtime_capacities 'a shard without room for a run is built'
caller_mutant vb_runtime/src/shard/contract_validation.rs 'may_bind(retry_required, contract_promise(contract))' 'may_bind(false, contract_promise(contract))' \
    validate_action_binding 'a retry of a harmful action is bound'
caller_mutant vb_runtime/src/shard/fixed_timers.rs 'may_set(self.get(run).is_some(), self.len, capacity, places)' 'may_set(false, self.len, capacity, places)' \
    reserve 'a run that replaces its timer is refused by a full table'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_001/completion_helpers.rs \
    'state.registered_execution = state.registered_execution.after_settled(false);' '' \
    write_action_completion_frame 'the next call of a recovered run is refused'
caller_mutant vb_runtime/src/shard/helpers/action.rs 'closes_step(step_runs, action, ticket.action.get())' 'closes_step(true, action, ticket.action.get())' \
    validate_action_completion 'a step that is done is closed again'
caller_mutant vb_runtime/src/shard/ask_authority.rs 'open == Some(answer.ticket),' 'open.is_some(),' \
    owns_pending_ask_answer 'any open question takes the answer'
caller_mutant vb_runtime/src/runtime/completion_observation.rs '.map(|taint| taint == Taint::Clean)' '.map(|_| true)' \
    observe_result 'the label of a result is not looked at'
caller_mutant vb_runtime/src/runtime/registered_executor/gate_approval.rs 'run_attempt: ticket.run_attempt,' 'run_attempt: approval.binding.attempt,' \
    verify_live_binding 'the attempt that runs is not looked at'
caller_mutant vb_runtime/src/runtime/registered_executor/gate_approval.rs '    verify_live_binding(events, approval, context, ticket)?;' '' \
    verify_bound_dispatch 'what an approval was given for is not compared when it is used'
stray=crates/vb_runtime/src/shard/resume_decision_shortcut.rs
printf 'fn shortcut() -> bool { resume_decision(false, true, false, false) == ResumeDecision::Drive }\n' > "$stray"
expect_rejected_binding 'a second caller of a proved decision' "$stray calls a proved kernel outside its pins"
rm "$stray"


cp "$ipc/bounded.rs" original.rs
replace_once "$ipc/bounded.rs" 'limits::check(payload.len(), max.get())' 'limits::check(payload.len(), usize::MAX)'
expect_rejected_binding 'payload bypasses configured limit' 'payload limit wiring mismatch'
mv original.rs "$ipc/bounded.rs"

cp "$core/engine/step.rs" original.rs
replace_once "$core/engine/step.rs" 'record_requested_mark(run, pc, &signal)?;' 'run.mark_succeeded(pc)?;'
expect_rejected_binding 'signal mark call bypass' 'signal mark wiring mismatch'
mv original.rs "$core/engine/step.rs"
cp "$core/engine/step.rs" original.rs
replace_once "$core/engine/step.rs" 'Some(state) => run.write_step_state(step, state),' 'Some(_) => run.mark_succeeded(step),'
expect_rejected_binding 'signal mark bypass' 'signal mark wiring mismatch'
mv original.rs "$core/engine/step.rs"
cp "$core/engine/signals.rs" original.rs
replace_once "$core/engine/signals.rs" 'budget::take(&mut self.remaining, MAX_STEP_BUDGET)' 'budget::take(&mut self.remaining, u64::MAX)'
expect_rejected_binding 'step budget limit bypass' 'step budget wiring mismatch'
mv original.rs "$core/engine/signals.rs"
cp "$storage/recovery/retry_authority.rs" original.rs
replace_once "$storage/recovery/retry_authority.rs" 'identity(&old.ticket, old.input, old.output)' 'identity(&old.ticket, input, output)'
expect_rejected_binding 'retry compares offered slots to themselves' 'retry identity wiring mismatch'
mv original.rs "$storage/recovery/retry_authority.rs"
cp "$storage/recovery/retry_authority.rs" original.rs
replace_once "$storage/recovery/retry_authority.rs" 'fence: ticket.fencing_token,' 'fence: 0,'
expect_rejected_binding 'retry discards the fence' 'retry wiring mismatch in identity'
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
replace_once "$control" 'self.add_executed_step_delta(run, state.frame.executed());' 'self.add_executed_step_delta(run, 0);'
expect_rejected_binding 'terminal commit discards restored execution delta' 'terminal decision wiring mismatch'
mv original.rs "$control"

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
