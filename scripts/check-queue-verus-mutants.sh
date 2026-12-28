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
mkdir -p "$work/verification"
cp -R crates "$work/crates"
cp -R verification/verus "$work/verification/verus"
cd "$work"

gate() {
    cargo run --quiet --locked --manifest-path "$manifest" \
        -p velvet-ballistics-workspace-tests --bin dst-verus -- "$@"
}

replace_once() {
    ./replace-once "$1" "$1" "$2" "$3"
}

bash "$audit" "$PWD"
echo 'Baseline passed'

unbound=verification/verus/unbound.rs
printf 'use vstd::prelude::*;\nverus! {\npub(crate) proof fn orphan(n: nat) ensures n + 1 > n {}\n}\n' > "$unbound"
verus --no-cheating --crate-type=lib "$unbound"
if bash "$audit" "$PWD" wiring >audit.log 2>&1 || ! grep -Fxq "Unbound proof: $unbound" audit.log; then
    cat audit.log >&2
    exit 1
fi
echo 'Killed: unbound restricted proof'
mkdir -p verification/verus/production_inner
mv "$unbound" "verification/verus/production_inner/unbound.rs"
if bash "$audit" "$PWD" wiring >audit.log 2>&1 || ! grep -Fxq 'Unbound proof: verification/verus/production_inner/unbound.rs' audit.log; then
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

kernel_mutant() {
    local module="verification/verus/$1.rs" body="crates/$2"
    postcondition_mutant "$module" "$body" "$3" "$4" "$1: $5"
}

# One wrong production body for each proof with a kernel of its own.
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
kernel_mutant delivery_settlement vb_runtime/src/shard/delivery.rs \
    'refusal && before == after {' 'refusal {' 'a torn refusal is dropped'
kernel_mutant listener_policy vb_ipc/src/server/listener_policy.rs \
    'AcceptOutcome::Failed => AcceptStep::Later' 'AcceptOutcome::Failed => AcceptStep::Stop' 'no free descriptor stops the listener'
kernel_mutant startup_policy velvet_ballistics/src/ipc_serve/startup_policy.rs \
    'RunOutcome::NoPlace if can_wait =>' 'RunOutcome::NoPlace =>' 'the waiting line has no end'
kernel_mutant parallel_ledger vb_runtime/src/recovery/full/parallel_ledger.rs \
    'current.checked_sub(count)' 'Some(current.saturating_sub(count))' 'a history that closes too much passes'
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
kernel_mutant action_record vb_storage/src/recovery/action_record_kernel.rs \
    '        (_, Held::Nothing) if resolved => Verdict::Blocked,
' '' 'a failed action is completed'
kernel_mutant action_record vb_storage/src/recovery/action_record_kernel.rs \
    'matches!(schedule, Held::Same) && !granted' 'matches!(schedule, Held::Same)' 'a retry is granted twice'
kernel_mutant run_frame_invariant vb_core/src/frame/dimensions.rs \
    '    } else if first >= steps {' '    } else if first > steps {' 'a run starts after its last step'
kernel_mutant replay_push_limit vb_storage/src/journal/replay/push_limit.rs \
    '    if held < limit {' '    if held <= limit {' 'one row over the replay limit'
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
    'Some(free) if wanted > free => Places::Full,' 'Some(0) => Places::Full,' 'a group passes the queue capacity'
kernel_mutant gate_window vb_runtime/src/manual_gate/window.rs \
    'Some(deadline) if at > deadline' 'Some(deadline) if at >= deadline' 'the deadline itself is late'
kernel_mutant retry_backoff vb_runtime/src/engine/retry_math/backoff.rs \
    'Some(next) if left > 1 =>' 'Some(next) if left > 0 =>' 'one attempt too many'
kernel_mutant journal_ledger vb_runtime/src/shard/journal_ledger.rs \
    'Some(limit) => bytes > limit,' 'Some(limit) => bytes > limit.saturating_add(1),' 'one byte over the journal budget'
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
kernel_mutant replay_attempt vb_storage/src/recovery/replay/attempt_kernel.rs \
    'or_first(attempt) < newest' 'or_first(attempt) <= newest' 'the rows of the running attempt are dropped'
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
    '    moved.rotate_left(1);
    if let Some(slot)' '    moved.rotate_right(1);
    if let Some(slot)' 'the timers lose their order when one goes'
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

expect_rejected_binding() {
    if bash "$audit" "$PWD" wiring > audit.log 2>&1; then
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
kernel_mutant gate_binding vb_runtime/src/shard/helpers/gate_binding.rs \
    '} else if compared.bound_attempt != compared.run_attempt {' '} else if compared.bound_attempt > compared.run_attempt {' 'an approval outlives a retry'
caller_mutant() {
    local file="crates/$1"
    cp "$file" original.rs
    replace_once "$file" "$2" "$3"
    expect_rejected_binding "$5" "$4 in $file differs from its pinned use"
    mv original.rs "$file"
}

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
caller_mutant vb_core/src/workflow/forward_edges.rs "progress::advances(ci, target.as_usize())" "progress::advances(0, target.as_usize())" validate_forward_target "nonzero backwards jump passes"
caller_mutant vb_core/src/workflow/loop_regions/pairing.rs "first.control.get()," "first.body.get()," disjoint_or_nested "first loop has no span"
caller_mutant vb_core/src/workflow/loop_regions.rs "self.control.get(), step.get()" "self.done.get(), step.get()" contains "include done in loop"
caller_mutant vb_runtime/src/shard/impl_parts/chunk_001/dispatch_delivery.rs \
    'settle(result.is_err(), refusal, before, after, ended)' 'settle(result.is_err(), true, before, before, ended)' \
    settle_delivery 'every torn refusal is called clean'
caller_mutant vb_ipc/src/server/reactor.rs 'Ok(step == AcceptStep::Continue)' \
    'Ok(step != AcceptStep::Stop)' accept_step 'a refused accept is tried without end'
caller_mutant velvet_ballistics/src/ipc_serve/startup.rs 'let result = self.try_recover(stored);' \
    'let result = self.try_recover(stored).or(Ok(()));' recover_one 'a run that cannot start is called started'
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
caller_mutant vb_storage/src/recovery/retry_authority.rs 'same_ticket: *ticket == previous,' 'same_ticket: true,' \
    row 'any completion ends the invocation'
caller_mutant vb_compile/src/mod_compile_lowering/canonical_branch_body.rs \
    'result = body_values::keep_last(result, candidate);' 'result = body_values::keep_last(None, candidate);' \
    emit_typed_body_inner 'a body forgets its earlier value'

caller_mutant vb_storage/src/recovery/types/replay.rs 'action_record_kernel::complete(schedule, completion, resolved)' \
    'action_record_kernel::complete(schedule, completion, false)' mark_completed_envelope_effect 'a finished action completes again'
caller_mutant vb_core/src/frame/parts/impl_001_construct.rs '            self.slot_count,
        );' '            slot_count,
        );' reinitialize 'a frame is reused with another number of slots'
caller_mutant vb_storage/src/journal/replay.rs 'push_limit::push(current_len, limit.max_events())' \
    'push_limit::push(0, limit.max_events())' classify_replay_push_len 'the replay limit never counts'
caller_mutant vb_storage/src/batch/append_event.rs 'stage_guard::grow(self.staged_bytes,' \
    'stage_guard::grow(0,' staged_bytes_with 'a batch forgets what it holds'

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
caller_mutant vb_storage/src/queue/writer/group.rs 'super::require_places(state.pending.len(), event_count.get(), self.capacity)?;' \
    'super::require_places(state.pending.len(), 1, self.capacity)?;' checked_batch_bytes 'a group counts as one entry'
caller_mutant vb_runtime/src/manual_gate/bound_open.rs 'Moment::InTime | Moment::BeforeOpen => Err(GateError::NotTimedOut)' \
    'Moment::InTime | Moment::BeforeOpen => Ok(())' check_escalation_window 'a gate times out before its deadline'
caller_mutant vb_runtime/src/engine/retry_math.rs 'backoff::tries(cursor.attempt, cursor.remaining, self.max_attempts)' \
    'backoff::tries(cursor.attempt, cursor.remaining, u16::MAX)' validate_cursor 'a cursor ignores the policy limit'
caller_mutant vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/journal_bytes.rs 'budget.map(|budget| budget.max_journal_bytes_total),' 'None,' \
    journal_bytes_exceeds_budget 'no run has a journal budget'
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
        .find(|event| reschedule_kernel' '        .iter()
        .find(|event| reschedule_kernel' failed_ticket_schedule 'the oldest schedule of the step is compared'
caller_mutant vb_storage/src/recovery/replay/core.rs 'let order = sequence::judge(event.run_id() == run, expected, seq);' \
    'let order = sequence::judge(event.run_id() == run, seq, seq);' number_behind 'a handed history may have gaps'
caller_mutant vb_storage/src/journal/replay.rs 'one_number(key_seq.get(), envelope_seq, event.seq().get())' \
    'one_number(key_seq.get(), key_seq.get(), event.seq().get())' validate_replay_key_sequence 'the envelope number is not compared'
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
