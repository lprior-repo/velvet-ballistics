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
    -Ftimings -Fdump-fhir)
check() {
    (cd "$work" && flux "${args[@]}" --out-dir "$work" "$@")
}
check "$root/verification/flux/guards.rs" 2>&1 | tee "$work/baseline.log"
sed -E $'s/\x1b\\[[0-9;]*m//g' "$work/baseline.log" | grep -E '^summary\. [1-9][0-9]* functions processed: [1-9][0-9]* checked; 0 trusted; 0 ignored\.' > /dev/null
jq -e '[.functions[].def_path] | contains(["budget::capped", "dimension::fits", "timer_authority::matches_generation", "retry::valid_ticket", "retry::can_advance", "rearm_bounds::owns_failure", "rearm_bounds::advances", "parallel_capacity::within_limit", "account::limit_holds", "ticket_kernel::in_bounds", "ticket_kernel::recorded_attempt", "decision::certificate_is_current", "decision::grants_nothing_extra", "fencing_kernel::restored_counter", "run_limits::within", "arena_cap::has_room", "step_edge::step_edge_allowed", "lifetime_kernel::is_over", "append_baseline::may_append", "authorization::separation_applies", "connection_policy::starts_clock", "page_identity::same_slot", "page_identity::same_page", "iteration_bounds::admits", "iteration_bounds::has_item", "lane_limits::fits", "lane_limits::pending", "lane_limits::smaller", "loop_guards::ordered", "loop_guards::backedge", "loop_guards::contains", "action_bounds::payload", "action_bounds::declared", "action_bounds::addressable", "action_bounds::reported", "action_bounds::incrementable", "dispatch_guard::input_fits", "dispatch_guard::identity", "dispatch_guard::another", "value_bounds::within", "value_bounds::paired", "value_bounds::exists", "value_bounds::budget", "ticket_match::permitted", "ticket_match::at", "name_rules::bounded", "name_rules::nonempty", "branch_bounds::valid", "branch_bounds::has_previous", "branch_bounds::append_last", "operand_bounds::fits", "operand_bounds::room", "operand_bounds::empty", "operand_bounds::same_key", "operand_policy::remaining", "lane_owner::prefer", "lane_owner::owns", "lane_owner::active", "step_route::contracted", "nested_bounds::eligible", "nested_bounds::possible", "nested_bounds::endpoints", "nested_bounds::inner", "page_kernel::within", "page_kernel::progresses", "page_kernel::stable", "page_kernel::timely", "run_table::has_room"])' "$work/log/guards-timings.json" > /dev/null
grep -Fxq 'fn(u64[requested], u64[available]) -> bool[(requested <= available)]' "$work/log/guards.dimension-fits.fhir"
grep -Fxq 'fn(u64[current], u64[captured]) -> bool[(current == captured)]' "$work/log/guards.timer_authority-matches_generation.fhir"
# The mutants change copies of every production file that the root compiles.
mkdir -p "$work/verification/flux"
cp verification/flux/guards.rs "$work/verification/flux/guards.rs"
sed -n 's|^#\[path = "../../\(.*\)"\]$|\1|p' verification/flux/guards.rs | while IFS= read -r file; do
    mkdir -p "$work/$(dirname "$file")"
    cp "$file" "$work/$file"
done
rustc --edition 2024 scripts/dst-replace.rs -o "$work/replace-once"
mutant() {
    local file=$1 from=$2 to=$3 name=$4
    "$work/replace-once" "$file" "$work/$file" "$from" "$to"
    if check "$work/verification/flux/guards.rs" --error-format=json >"$work/$name.log" 2>&1; then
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
mutant "$separation" '    high_risk || separation_distinct' '    high_risk && separation_distinct' own_approval
mutant "$connection" '    buffered == 0' '    buffered > 0' endless_frame
mutant "$pages" '    count <= limit' '    count < limit' full_collection
mutant "$runs" '    held < capacity' '    held <= capacity' one_run_over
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
