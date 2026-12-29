#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
mkdir -p target/flux-guards
work=$(mktemp -d "$root/target/flux-guards/run.XXXXXXXX")
budget=crates/vb_core/src/engine/signals/budget.rs
dim=crates/vb_core/src/budget/dimension.rs
retry=crates/vb_core/src/action/retry.rs
rearm=crates/vb_core/src/frame/rearm_bounds.rs
timer=crates/vb_runtime/src/shard/timer_authority.rs
capacity=crates/vb_core/src/frame/parallel_capacity.rs
quota=crates/vb_runtime/src/quota/account.rs
ticket=crates/vb_runtime/src/shard/ticket_kernel.rs
admission=crates/vb_runtime/src/admission/decision.rs
fence=crates/vb_runtime/src/shard/fencing_kernel.rs
limits=crates/vb_runtime/src/shard/run_limits.rs
arena=crates/vb_core/src/value_store/arena_cap.rs
edge=crates/vb_core/src/workflow/step_edge.rs
lifetime=crates/vb_core/src/budget/lifetime_kernel.rs
baseline=crates/vb_storage/src/journal/append_baseline.rs
separation=crates/vb_core/src/manual_gate/authorization.rs
connection=crates/vb_ipc/src/server/connection_policy.rs
iteration_bounds=crates/vb_runtime/src/primitives/iteration_bounds.rs
lane_limits=crates/vb_runtime/src/engine/execute/lane_limits.rs
loop_guards=crates/vb_runtime/src/engine/drive/loop_guards.rs
action_bounds=crates/vb_core/src/action/action_bounds.rs
dispatch_guard=crates/vb_runtime/src/action/dispatch_guard.rs
value_bounds=crates/vb_core/src/value_store/value_bounds.rs
ticket_match=crates/vb_core/src/action/ticket_match.rs
name_rules=crates/vb_core/src/action/name_rules.rs
branch_bounds=crates/vb_runtime/src/primitives/branch_bounds.rs
operand_bounds=crates/vb_core/src/engine/expr_eval/operand_bounds.rs
operand_policy=crates/vb_core/src/engine/operand_policy.rs
lane_owner=crates/vb_runtime/src/engine/lane_owner.rs
step_route=crates/vb_runtime/src/engine/step_route.rs
nested_bounds=crates/vb_core/src/engine/validate/nested_bounds.rs
pages=crates/vb_runtime/src/primitives/collect/page_kernel.rs
identity=crates/vb_runtime/src/primitives/collect/page_identity.rs
runs=crates/vb_runtime/src/shard/run_table.rs
places=crates/vb_runtime/src/shard/helpers/capacity.rs
moves=crates/vb_runtime/src/shard/types/migration/move_kernel.rs
args=(--edition 2024 --crate-type lib --cfg flux -A dead_code -Fsolver=z3 -Fsummary=on
    -Ftimings -Fdump-fhir -Fcheck-overflow=strict)
check() {
    (cd "$work" && flux "${args[@]}" --out-dir "$work" "$@")
}
prepare_mutants() {
    # The mutants change copies of every production file that the root compiles.
    mkdir -p "$work/verification/flux"
    cp "verification/flux/$suite.rs" "$work/verification/flux/$suite.rs"
    sed -n 's|^#\[path = "../../\(.*\)"\]$|\1|p' "verification/flux/$suite.rs" | while IFS= read -r file; do
        mkdir -p "$work/$(dirname "$file")"
        cp "$file" "$work/$file"
    done
}
rustc --edition 2024 scripts/dst-replace.rs -o "$work/replace-once"
mutant() {
    local file=$1 from=$2 to=$3 name=$4
    "$work/replace-once" "$file" "$work/$file" "$from" "$to"
    if check "$work/verification/flux/$suite.rs" --error-format=json >"$work/$name.log" 2>&1; then
        printf 'Flux accepted %s\n' "$name" >&2
        return 1
    fi
    jq -Rse --arg file "$file" --arg changed "$to" '
        split("\n") | map(fromjson?) | any(.level == "error" and
            (.message | test("refinement type error"; "i")) and
            any(.spans[]?; .is_primary and (.file_name | endswith($file)) and
                any(.text[]?; .text | contains($changed | split("\n") | last))))' "$work/$name.log" > /dev/null || {
        cat "$work/$name.log" >&2
        return 1
    }
    cp "$file" "$work/$file"
    printf 'Flux rejected %s\n' "$name"
}
suite=transitions
table=crates/vb_runtime/src/shard/timer_table.rs
depth=crates/vb_runtime/src/action_queue/depth.rs
history=crates/vb_runtime/src/shard/history_room.rs
rows=crates/vb_runtime/src/engine/drive/tick_rows.rs
rustc --edition 2024 -A dead_code --test verification/flux/transitions.rs -o "$work/transitions-test"
"$work/transitions-test"
check "$root/verification/flux/transitions.rs" 2>&1 | tee "$work/transitions.log"
sed -E $'s/\x1b\[[0-9;]*m//g' "$work/transitions.log" | grep -E '^summary\. [1-9][0-9]* functions processed: [1-9][0-9]* checked; 0 trusted; 0 ignored\.' > /dev/null
jq -e '[.functions[].def_path] | contains(["timer_table::may_set", "depth::full", "depth::remaining", "history_room::may_serve", "tick_rows::may_start_step", "tick_rows::tick_row_limit", "tick_rows::units_within"])' "$work/log/transitions-timings.json" > /dev/null
grep -Fxq 'fn(bool[has_timer], usize[used], usize[capacity], usize[places]) -> bool[(has_timer || ((used < capacity) && (used < places)))]' "$work/log/transitions.timer_table-may_set.fhir"
grep -Fxq 'fn(usize[used], usize[capacity]) -> bool[(used >= capacity)]' "$work/log/transitions.depth-full.fhir"
grep -Fxq 'fn(usize[used], usize[capacity]) -> {n:_. usize[n] | (((used >= capacity) && (n == 0)) || ((used < capacity) && (n == (capacity - used))))}' "$work/log/transitions.depth-remaining.fhir"
grep -Fxq 'fn(u64[held], u64[serving], u64[ending], u64[limit]) -> bool[(((held + serving) + ending) <= limit)]' "$work/log/transitions.history_room-may_serve.fhir"
grep -Fxq 'fn(usize[rows_used], usize[limit], usize[worst_case]) -> bool[((rows_used + worst_case) <= limit)]' "$work/log/transitions.tick_rows-may_start_step.fhir"
grep -Fxq 'fn(usize[capacity], usize[room], usize[trailer]) -> {n:_. usize[n] | (((room < trailer) && (n == 0)) || ((((room >= trailer) && (n <= capacity)) && ((n + trailer) <= room)) && ((n == capacity) || ((n + trailer) == room))))}' "$work/log/transitions.tick_rows-tick_row_limit.fhir"
grep -Fxq 'fn(usize[limit], usize[worst_case]) -> {n:_. usize[n] | (((worst_case == 0) && (n == 0)) || ((worst_case > 0) && (n == (limit / worst_case))))}' "$work/log/transitions.tick_rows-units_within.fhir"
prepare_mutants
source scripts/flux-restore.sh
(source scripts/flux-startup.sh)
mutant "$table" '    has_timer || (used < capacity && used < places)' '    has_timer || (used <= capacity && used < places)' timer_capacity
mutant "$table" '    has_timer || (used < capacity && used < places)' '    has_timer || (used < capacity && used <= places)' timer_places
mutant "$table" '    has_timer || (used < capacity && used < places)' '    used < capacity && used < places' timer_replacement
mutant "$depth" '    used >= capacity' '    used > capacity' queue_full
mutant "$depth" '        Some(left) => left,' '        Some(left) => capacity,' queue_remaining
mutant "$history" '            Some(usable) => serving <= usable,' '            Some(usable) => return serving < usable,' history_exact_fit
mutant "$history" '            None => false,' '            None => return true,' history_no_ending
mutant "$rows" '        Some(room) => worst_case <= room,' '        Some(room) => worst_case < room,' tick_exact_fit
mutant "$rows" '        Some(usable) if usable < capacity => usable,' '        Some(usable) if usable < capacity => room,' tick_lost_trailer
mutant "$rows" '        Some(_) => capacity,' '        Some(_) => room,' tick_buffer_overrun
mutant "$rows" '        Some(units) => units,' '        Some(units) => limit,' tick_unit_budget
mutant "$rows" $'        Some(units) => units,\n        None => 0,' $'        Some(units) => units,\n        None => limit,' tick_zero_width

suite=guards
# Flux automatically trusts macro spans. Keep the source check, then verify
# *all* bodies again with rustc's derive expansions at root spans.
check "$root/verification/flux/guards.rs" 2>&1 | tee "$work/direct.log"
(cd "$work" && flux --edition 2024 --crate-type lib --cfg flux -Fsummary=off \
    -Zunpretty=expanded "$root/verification/flux/guards.rs") |
    python3 scripts/flux-derives.py expand > "$work/expanded.rs"
check "$work/expanded.rs" 2>&1 | tee "$work/baseline.log"
python3 scripts/flux-derives.py audit "$work"
sed -E $'s/\x1b\\[[0-9;]*m//g' "$work/baseline.log" | grep -E '^summary\. [1-9][0-9]* functions processed: [1-9][0-9]* checked; 0 trusted; 0 ignored\.' > /dev/null
jq -e '[.functions[].def_path] | contains(["budget::capped", "dimension::fits", "timer_authority::matches_generation", "retry::valid_ticket", "retry::can_advance", "rearm_bounds::owns_failure", "rearm_bounds::advances", "parallel_capacity::within_limit", "account::limit_holds", "ticket_kernel::in_bounds", "ticket_kernel::recorded_attempt", "decision::certificate_is_current", "decision::grants_nothing_extra", "fencing_kernel::restored_counter", "run_limits::within", "arena_cap::has_room", "step_edge::step_edge_allowed", "lifetime_kernel::is_over", "append_baseline::may_append", "authorization::separation_applies", "connection_policy::starts_clock", "page_kernel::within", "run_table::has_room", "limit_policy::bounded", "limit_policy::deadline", "limit_policy::on_time", "limit_policy::fits", "frame_size::admitted", "frame_size::complete", "answer_ticket::step", "answer_ticket::valid", "poll_policy::earlier", "receipt_guard::room", "receipt_guard::bounded", "stage_limit::within", "ticket_guard::in_capacity", "ticket_guard::next_fits", "ticket_guard::delay_fits", "ticket_guard::successor", "ticket_guard::timely", "register_policy::shape", "pack_list::populated", "pack_list::ordered", "pack_list::complete", "pack_list::envelope", "submission_policy::exact_grants", "payload_bound::fits_payload", "status_byte::index_status_allowed", "push_limit::has_place", "key_guard::usable_run", "digest_binding::newer", "trim_scope::owns_key", "trim_scope::before_snapshot", "batch_shape::batch_head", "batch_shape::singleton", "submission_origin::has_started", "interval::covers", "interval::compatible", "compile_limits::fits_count", "compile_limits::fits_amount", "compile_limits::positive", "bundle_limits::bound_to", "bundle_limits::blob_cap", "bundle_limits::admits", "lane_order::interior", "lane_order::tighten", "lane_order::in_lane", "input_bounds::accepts", "input_bounds::empty", "input_bounds::negative", "peak_policy::effective", "peak_policy::peak", "peak_policy::accounted", "loop_policy::paired", "loop_policy::enters", "loop_policy::exits", "loop_policy::supported", "source_policy::accommodates", "source_policy::consistent", "source_policy::ordered", "target_policy::available", "target_policy::routed", "target_policy::distinct", "bundle_limits::before", "peak_policy::accumulate", "scope_policy::same_lane", "scope_policy::belongs", "scope_policy::covered", "scope_policy::ready", "scope_policy::needs_backedge", "stack_policy::observe", "stack_policy::exact", "loop_policy::owns", "progress::advances", "budget_bounds::within", "budget_bounds::positive", "graph_domain::in_range", "graph_domain::compose_gathers", "lane_bounds::forward", "lane_bounds::inside", "lane_bounds::nonempty", "lane_bounds::stops", "loop_width::width", "loop_width::passes", "loop_width::active", "gate_identity::text", "choice_peak::peak", "choice_peak::shape", "page_identity::same_slot", "page_identity::same_page", "iteration_bounds::admits", "iteration_bounds::has_item", "lane_limits::fits", "lane_limits::pending", "lane_limits::smaller", "loop_guards::ordered", "loop_guards::backedge", "loop_guards::contains", "action_bounds::payload", "action_bounds::declared", "action_bounds::addressable", "action_bounds::reported", "action_bounds::incrementable", "dispatch_guard::input_fits", "dispatch_guard::identity", "dispatch_guard::another", "value_bounds::within", "value_bounds::paired", "value_bounds::exists", "value_bounds::budget", "ticket_match::permitted", "ticket_match::at", "name_rules::bounded", "name_rules::nonempty", "branch_bounds::valid", "branch_bounds::has_previous", "branch_bounds::append_last", "operand_bounds::fits", "operand_bounds::room", "operand_bounds::empty", "operand_bounds::same_key", "operand_policy::remaining", "lane_owner::prefer", "lane_owner::owns", "lane_owner::active", "step_route::contracted", "nested_bounds::eligible", "nested_bounds::possible", "nested_bounds::endpoints", "nested_bounds::inner", "page_kernel::progresses", "page_kernel::stable", "page_kernel::timely"])' "$work/log/guards-timings.json" > /dev/null
grep -Fxq 'fn(u64[requested], u64[available]) -> bool[(requested <= available)]' "$work/log/guards.dimension-fits.fhir"
grep -Fxq 'fn(u64[current], u64[captured]) -> bool[(current == captured)]' "$work/log/guards.timer_authority-matches_generation.fhir"
# A false postcondition on the generated comparison must fail in its body.
"$work/replace-once" "$work/expanded.rs" "$work/false_eq.rs" \
    'fn eq(&self, other: &Reserve)' \
    $'#[flux_tool::sig(fn(&Self, &Self) -> bool[false])]\n        fn eq(&self, other: &Reserve)'
if check "$work/false_eq.rs" --error-format=json >"$work/false_eq.log" 2>&1; then
    echo 'Flux accepted false derived equality' >&2
    exit 1
fi
jq -Rse --arg file "$work/false_eq.rs" '
    split("\n") | map(fromjson?) | any(.level == "error" and .message == "refinement type error" and
        any(.spans[]?; .is_primary and .file_name == $file and
            any(.text[]?; .text | contains("__self_discr == __arg1_discr &&"))))' "$work/false_eq.log" >/dev/null
printf 'Flux rejected false derived equality\n'
prepare_mutants
source scripts/flux-checkpoint.sh
mutant "$budget" 'if requested > limit' 'if requested < limit' uncapped_budget
mutant "$dim" '    requested <= available' '    requested < available' exact_capacity
mutant "$timer" '    current == captured' '    current >= captured' stale_generation
mutant "$retry" '    ticket > 0 && ticket <= limit' '    ticket <= limit' zero_ticket
mutant "$retry" '    attempt > 0 && attempt < limit' '    attempt > 0 && attempt <= limit' retry_after_exhaustion
mutant "$rearm" '    body <= failed && failed < control' '    body <= failed && failed <= control' control_as_failure
mutant "$rearm" '    current < handler && handler <= control' '    current <= handler && handler <= control' self_handler
mutant "$capacity" "    requested <= limit" "    requested < limit" exact_parallel_capacity
mutant "$quota" '    used <= limit' '    used < limit' full_quota
mutant "$ticket" '    attempt != 0 && capacity != 0 && attempt <= capacity' '    capacity != 0 && attempt <= capacity' attempt_zero
mutant "$ticket" $'    if offered > recorded {\n        offered' $'    if offered > recorded {\n        recorded' forgotten_attempt
mutant "$admission" '    accepted_at >= required_at_least' '    accepted_at <= required_at_least' old_certificate
mutant "$admission" '    required == granted' '    required <= granted' extra_capability
mutant "$fence" $'    if journaled > counter {\n        journaled' $'    if journaled > counter {\n        counter' lowered_fence
mutant "$limits" '    used <= limit' '    used != limit' overdrawn_budget
mutant "$arena" '    cap == 0 || total < cap' '    cap == 0 || total <= cap' one_entry_over
mutant "$edge" '    next == previous || successor_found' '    next >= previous || successor_found' forward_jump
mutant "$lifetime" '    now > deadline' '    now >= deadline' early_expiry
mutant "$baseline" '    seq >= baseline' '    seq > baseline' first_kept_row
mutant crates/vb_storage/src/inputs/submission/submission_origin.rs '    origin <= now' '    origin < now' origin_at_current_time
mutant crates/vb_storage/src/queue/writer/group/batch_shape.rs '    position == 0' '    position <= 1' extra_batch_head
mutant crates/vb_storage/src/queue/writer/group/batch_shape.rs '    count == 1' '    count <= 1' empty_singleton
mutant crates/vb_storage/src/keys/trim_scope.rs '    owner == run' '    owner >= run' foreign_trim_key
mutant crates/vb_storage/src/keys/trim_scope.rs '    seq < cutoff' '    seq <= cutoff' inclusive_snapshot_cutoff
mutant crates/vb_storage/src/payload_bound.rs '    size <= cap' '    size < cap' payload_bound_boundary
mutant crates/vb_storage/src/receipt_guard.rs '    size <= limit' '    size < limit' receipt_size
mutant crates/vb_storage/src/receipt_guard.rs '    count < cap' '    count <= cap' receipt_count
mutant crates/vb_storage/src/stage_limit.rs '    attempted <= limit' '    attempted < limit' stage_limit_boundary
mutant crates/vb_storage/src/ticket_guard.rs '    next == expected && next <= capacity' '    next != expected && next <= capacity' ticket_guard_0
mutant crates/vb_storage/src/ticket_guard.rs '    delay != 0 && delay <= maximum' '    delay != 0 && delay < maximum' ticket_guard_1
mutant crates/vb_storage/src/ticket_guard.rs '    run_attempt != 0 && attempt != 0 && attempt <= capacity' '    run_attempt != 0 && attempt != 0 && attempt < capacity' ticket_guard_boundary
mutant crates/vb_storage/src/register_policy.rs 'timeout <= 60_000' 'timeout < 60_000' register_policy_boundary
mutant crates/vb_storage/src/pack_list.rs '    previous < next' '    previous <= next' pack_list_0
mutant crates/vb_storage/src/pack_list.rs '    count == expected' '    count >= expected' pack_list_1
mutant crates/vb_storage/src/pack_list.rs '    policy && count <= maximum && digest' '    policy && count <= maximum' pack_list_2
mutant crates/vb_storage/src/pack_list.rs '    count != 0 && count <= maximum' '    count <= maximum' pack_list_boundary
mutant crates/vb_storage/src/submission_policy.rs '    required == granted' '    required <= granted' submission_policy_boundary
mutant crates/vb_storage/src/digest_binding.rs '    held < incoming' '    held <= incoming' artifact_sequence_tie
mutant crates/vb_storage/src/keys/key_guard.rs '    run != 0' '    run > 1' reject_first_run
mutant crates/vb_storage/src/journal/replay/push_limit.rs '    held < limit' '    held <= limit' zero_replay
mutant crates/vb_storage/src/status_byte.rs '    !custom || byte >= first_custom' '    !custom || byte > first_custom' first_custom_status
mutant "$separation" '    high_risk || separation_distinct' '    high_risk && separation_distinct' own_approval
mutant "$connection" '    buffered == 0' '    buffered > 0' endless_frame
mutant "$pages" '    count <= limit' '    count < limit' full_collection
mutant "$runs" '    held < capacity' '    held <= capacity' one_run_over
mutant crates/vb_http/src/limit_policy.rs 'value != 0 && value <= cap' 'value <= cap' zero_http_limit
mutant crates/vb_http/src/limit_policy.rs 'nanos != 0 && nanos <= 60_000_000_000' 'nanos != 0 && nanos < 60_000_000_000' exact_http_deadline
mutant crates/vb_ipc/src/frame_size.rs '    payload <= limit' '    payload < limit' exact_command_size
mutant crates/vb_ipc/src/server/answer_ticket.rs '    ticket < 131_072' '    ticket <= 131_072' invalid_ticket
mutant crates/vb_ipc/src/server/answer_ticket.rs '    ticket < 65_536' '    ticket <= 65_536' first_slot_as_step
mutant crates/vb_ipc/src/frame_size.rs '    actual == declared' '    actual <= declared' partial_frame
mutant crates/vb_http/src/limit_policy.rs '    elapsed <= budget' '    elapsed < budget' exact_observation_deadline
mutant crates/vb_http/src/limit_policy.rs '    bytes <= cap' '    bytes < cap' exact_header_size
mutant crates/vb_ipc/src/server/poll_policy.rs '    next < current' '    next > current' latest_poll_deadline
mutant "$pages" '    elapsed <= limit' '    elapsed < limit' early_collect_timeout
mutant "$pages" '    actual == expected' '    actual >= expected' growing_collection
mutant "$pages" '    size != 0' '    size > 1' single_item_page
mutant "$identity" '    current == observed' '    current >= observed' stale_collect_page
mutant "$identity" $'fn same_slot(recorded: u16, expected: u16) -> bool {\n    recorded == expected' $'fn same_slot(recorded: u16, expected: u16) -> bool {\n    recorded >= expected' foreign_collect_slot
mutant "$iteration_bounds" '    count <= limit' '    count < limit' iteration_exact_limit
mutant "$iteration_bounds" '    cursor < count' '    cursor <= count' iteration_past_end
mutant "$lane_limits" '    used <= ceiling' '    used < ceiling' lane_exact_bound
mutant "$lane_limits" '    done < total' '    done <= total' lane_past_end
mutant "$lane_limits" '    if a < b { a } else { b }' '    if a > b { a } else { b }' lane_larger_limit
mutant "$loop_guards" '    start < body && body < control && control < done' '    start <= body && body < control && control < done' loop_start_in_body
mutant "$loop_guards" '    pc == body && body < control' '    pc == body && body <= control' loop_self_edge
mutant "$loop_guards" '    body <= node && node <= control' '    body <= node && node < control' loop_latch_outside
mutant "$action_bounds" '    size <= limit' '    size < limit' action_bounds_payload
mutant "$action_bounds" '    slots != 0' '    slots > 1' action_bounds_declared
mutant "$action_bounds" '    index < count' '    index <= count' action_bounds_addressable
mutant "$action_bounds" '    size == claim' '    size >= claim' action_bounds_reported
mutant "$action_bounds" '    used < maximum' '    used <= maximum' action_bounds_incrementable
mutant "$dispatch_guard" '    actual <= limit' '    actual < limit' dispatch_guard_input_fits
mutant "$dispatch_guard" '    stored == requested' '    stored >= requested' dispatch_guard_identity
mutant "$dispatch_guard" '    attempt < cap' '    attempt <= cap' dispatch_guard_another
mutant "$value_bounds" '    count <= limit' '    count < limit' value_bounds_within
mutant "$value_bounds" '    values == markers' '    values >= markers' value_bounds_paired
mutant "$value_bounds" '    index < size' '    index <= size' value_bounds_exists
mutant "$value_bounds" '    value > 0 && value <= cap' '    value <= cap' value_bounds_budget
mutant "$places" '    places > 0 && places <= most' '    places <= most' no_place_at_all
mutant "$places" '    steps > 0' '    steps > 1' one_step_refused
mutant "$moves" '    waiting <= depth' '    waiting < depth' full_depth

mutant crates/vb_core/src/workflow/forward_edges/progress.rs '    target > source' '    target >= source' self_edge
mutant crates/vb_core/src/workflow/loop_regions/interval.rs '    lo <= step && step <= hi' '    lo <= step && step < hi' missing_control
mutant crates/vb_core/src/workflow/loop_regions/interval.rs '    b < c || d < a' '    b <= c || d < a' touching_intervals
mutant crates/vb_core/src/workflow/compile_limits.rs '    used <= limit' '    used < limit' reject_full_count
mutant crates/vb_core/src/workflow/compile_limits.rs '    amount <= cap' '    amount >= cap' inverted_cap
mutant crates/vb_core/src/workflow/compile_limits.rs '    budget != 0' '    budget == 0' empty_budget
mutant crates/vb_core/src/root_bundle/bundle_limits.rs '    saved != 0 && saved == declared' '    saved == declared' zero_bundle
mutant crates/vb_core/src/root_bundle/bundle_limits.rs 'if workflow < hard' 'if workflow > hard' larger_blob_limit
mutant crates/vb_core/src/root_bundle/bundle_limits.rs '    used <= ceiling' '    used < ceiling' full_bundle
mutant crates/vb_core/src/workflow/lane_order.rs '    owner < step && step < join' '    owner <= step && step < join' owner_as_entry
mutant crates/vb_core/src/workflow/lane_order.rs '        candidate' '        entry' self_boundary
mutant crates/vb_core/src/workflow/lane_order.rs '    entry <= target && target < bound' '    entry <= target && target <= bound' sibling_jump
mutant crates/vb_core/src/workflow/input_bounds.rs '    lower <= value && value <= upper' '    lower < value && value <= upper' exclude_lower
mutant crates/vb_core/src/workflow/input_bounds.rs '    upper < lower' '    upper <= lower' empty_singleton
mutant crates/vb_core/src/workflow/input_bounds.rs '    length < 0' '    length <= 0' negative_zero
mutant crates/vb_core/src/workflow/peak_policy.rs 'if items < lanes' 'if items > lanes' oversubscribe
mutant crates/vb_core/src/workflow/peak_policy.rs 'if child > prior' 'if child < prior' lose_peak
mutant crates/vb_core/src/workflow/peak_policy.rs '    seen == nested' '    seen != nested' invert_parent
mutant crates/vb_core/src/workflow/loop_policy.rs '    slot && body && done && lo < check' '    slot && body && done && lo <= check' body_as_check
mutant crates/vb_core/src/workflow/loop_policy.rs '    kind && start && body' '    kind && start' enter_middle
mutant crates/vb_core/src/workflow/loop_policy.rs '    done || finish || (error && later)' '    done || finish || error' backward_error
mutant crates/vb_core/src/workflow/loop_policy.rs '    !(inside && handler)' '    !inside' reject_internal
mutant crates/vb_core/src/workflow/source_policy.rs '    count <= capacity' '    count < capacity' full_symbols
mutant crates/vb_core/src/workflow/source_policy.rs '    declared == measured' '    declared >= measured' allow_extra_symbols
mutant crates/vb_core/src/workflow/source_policy.rs '    previous < alias' '    previous <= alias' duplicate_alias
mutant crates/vb_core/src/workflow/target_policy.rs '    index < count' '    index <= count' one_past_target
mutant crates/vb_core/src/workflow/target_policy.rs '    branches != 0 || fallback' '    branches != 0 && fallback' reject_fallback
mutant crates/vb_core/src/workflow/target_policy.rs '    body != done' '    body == done' alias_targets
mutant crates/vb_core/src/workflow/scope_policy.rs '    owner == expected_owner && entry == expected_entry' '    owner == expected_owner' miss_entry
mutant crates/vb_core/src/workflow/scope_policy.rs '    expected == owner' '    expected != owner' wrong_owner
mutant crates/vb_core/src/workflow/scope_policy.rs '    right_join && root && seen' '    right_join && root' missing_root
mutant crates/vb_core/src/workflow/scope_policy.rs '    !(first_success && !observed)' '    !first_success' ignore_success
mutant crates/vb_core/src/workflow/stack_policy.rs 'if high < depth' 'if high > depth' lose_stack_peak
mutant crates/vb_core/src/workflow/stack_policy.rs '    required == declared' '    required <= declared' padded_stack
mutant crates/vb_core/src/root_bundle/bundle_limits.rs '    position < boundary' '    position <= boundary' past_arena
mutant crates/vb_core/src/workflow/scope_policy.rs 'target <= origin' 'target < origin' unregistered_self_edge
mutant crates/vb_core/src/workflow/loop_policy.rs 'body == target && lo <= body && end <= hi' 'body == target && lo <= body' escaping_backedge

mutant crates/vb_core/src/budget/budget_bounds.rs '    used <= cap' '    used < cap' budget_bounds_within
mutant crates/vb_core/src/budget/budget_bounds.rs 'used != 0 && within' 'used == 0 && within' budget_bounds_positive
mutant crates/vb_core/src/budget/graph_domain.rs '    entry < count' '    entry <= count' graph_domain_in_range
mutant crates/vb_core/src/budget/graph_domain.rs 'count > 0 && (repeated' 'count > 1 && (repeated' graph_domain_compose_gathers
mutant crates/vb_core/src/budget/concurrent/lane_bounds.rs '    start < end' '    start <= end' lane_bounds_forward
mutant crates/vb_core/src/budget/concurrent/lane_bounds.rs 'forward(start, step) &&' 'forward(start, step) ||' lane_bounds_inside
mutant crates/vb_core/src/budget/concurrent/lane_bounds.rs '    count != 0' '    count > 1' lane_bounds_nonempty
mutant crates/vb_core/src/budget/concurrent/lane_bounds.rs '    step == boundary' '    step >= boundary' lane_bounds_stops
mutant crates/vb_core/src/budget/concurrent/loop_width.rs 'if count < slots' 'if count > slots' loop_width_width
mutant crates/vb_core/src/budget/concurrent/loop_width.rs 'if count == 0' 'if count == 1' loop_width_passes
mutant crates/vb_core/src/budget/concurrent/loop_width.rs 'parent && count != 0' 'parent || count != 0' loop_width_active
mutant crates/vb_core/src/manual_gate/gate_identity.rs '    !blank && bytes <= cap' '    !blank && bytes < cap' gate_identity_text
mutant crates/vb_core/src/budget/concurrent/choice_peak.rs 'if first >= next' 'if first < next' choice_peak_peak
mutant crates/vb_core/src/budget/concurrent/choice_peak.rs 'if next > first' 'if next < first' choice_peak_shape
mutant "$ticket_match" '    attempt > 0 && attempt <= capacity' '    attempt > 0 && attempt < capacity' ticket_match_permitted
mutant "$ticket_match" '    actual == expected' '    actual >= expected' ticket_match_at
mutant "$name_rules" '    bytes <= limit' '    bytes < limit' name_rules_bounded
mutant "$name_rules" '    bytes != 0' '    bytes > 1' name_rules_nonempty
mutant "$branch_bounds" '    target < count' '    target <= count' branch_bounds_valid
mutant "$branch_bounds" '    branch != 0' '    branch > 1' branch_bounds_has_previous
mutant "$branch_bounds" '    list && output != accumulator' '    list && output == accumulator' branch_bounds_append_last
mutant "$operand_bounds" '    capacity <= maximum' '    capacity < maximum' operand_bounds_fits
mutant "$operand_bounds" '    len < capacity' '    len <= capacity' operand_bounds_room
mutant "$operand_bounds" '    len == 0' '    len <= 1' operand_bounds_empty
mutant "$operand_bounds" '    actual == key' '    actual >= key' operand_bounds_same_key
mutant "$operand_policy" '    index < count' '    index <= count' operand_policy_remaining
mutant "$lane_owner" '    previous < candidate' '    previous > candidate' lane_owner_prefer
mutant "$lane_owner" '    end == owner' '    end <= owner' lane_owner_owns
mutant "$lane_owner" '    done == index && entry <= step && step < next' '    done == index && entry <= step && step <= next' lane_owner_active
mutant "$step_route" '    count != 0' '    count > 1' step_route_contracted
mutant "$nested_bounds" '    index < count && index != join' '    index <= count && index != join' nested_bounds_eligible
mutant "$nested_bounds" '    starts >= 2' '    starts > 2' nested_bounds_possible
mutant "$nested_bounds" '    entry < count && join < count' '    entry <= count && join < count' nested_bounds_endpoints
mutant "$nested_bounds" '    step != outer && start' '    start && step == outer' nested_bounds_inner
