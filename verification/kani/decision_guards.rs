#![forbid(unsafe_code)]
//! Independently stated refusal conditions on the actual production guards.
//! Both sides of each decision must be reachable, with no assumed inputs.

macro_rules! guard {
    ($proof:ident, $module:ident::$decision:ident, ($($arg:ident: $ty:ty),+), $reject:expr) => {
        #[kani::proof]
        fn $proof() {
            $(let $arg: $ty = kani::any();)+
            let accepted = $module::$decision($($arg),+);
            let rejected = $reject;
            assert!(accepted != rejected, stringify!($proof));
            kani::cover!(accepted, "accept");
            kani::cover!(rejected, "reject");
        }
    };
}

#[path = "../../crates/vb_core/src/action/action_bounds.rs"]
mod action_bounds;
#[path = "../../crates/vb_core/src/manual_gate/authorization.rs"]
mod authorization;
#[path = "../../crates/vb_runtime/src/primitives/branch_bounds.rs"]
mod branch_bounds;
#[path = "../../crates/vb_storage/src/digest_binding.rs"]
mod digest_binding;
#[path = "../../crates/vb_runtime/src/action/dispatch_guard.rs"]
mod dispatch_guard;
#[path = "../../crates/vb_ipc/src/frame_size.rs"]
mod frame_size;
#[path = "../../crates/vb_runtime/src/engine/lane_owner.rs"]
mod lane_owner;
#[path = "../../crates/vb_http/src/limit_policy.rs"]
mod limit_policy;
#[path = "../../crates/vb_runtime/src/shard/types/migration/move_kernel.rs"]
mod move_kernel;
#[path = "../../crates/vb_core/src/action/name_rules.rs"]
mod name_rules;
#[path = "../../crates/vb_core/src/engine/validate/nested_bounds.rs"]
mod nested_bounds;
#[path = "../../crates/vb_core/src/engine/expr_eval/operand_bounds.rs"]
mod operand_bounds;
#[path = "../../crates/vb_core/src/engine/operand_policy.rs"]
mod operand_policy;
#[path = "../../crates/vb_storage/src/pack_list.rs"]
mod pack_list;
#[path = "../../crates/vb_storage/src/payload_bound.rs"]
mod payload_bound;
#[path = "../../crates/vb_runtime/src/shard/helpers/capacity.rs"]
mod places;
#[path = "../../crates/vb_storage/src/receipt_guard.rs"]
mod receipt_guard;
#[path = "../../crates/vb_storage/src/register_policy.rs"]
mod register_policy;
#[path = "../../crates/vb_runtime/src/shard/run_limits.rs"]
mod run_limits;
#[path = "../../crates/vb_runtime/src/shard/run_table.rs"]
mod run_table;
#[path = "../../crates/vb_storage/src/stage_limit.rs"]
mod stage_limit;
#[path = "../../crates/vb_storage/src/status_byte.rs"]
mod status_byte;
#[path = "../../crates/vb_runtime/src/engine/step_route.rs"]
mod step_route;
#[path = "../../crates/vb_storage/src/submission_policy.rs"]
mod submission_policy;
#[path = "../../crates/vb_storage/src/ticket_guard.rs"]
mod ticket_guard;
#[path = "../../crates/vb_runtime/src/shard/ticket_kernel.rs"]
mod ticket_kernel;
#[path = "../../crates/vb_core/src/action/ticket_match.rs"]
mod ticket_match;
#[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"]
mod timer_authority;
#[path = "../../crates/vb_storage/src/keys/trim_scope.rs"]
mod trim_scope;
#[path = "../../crates/vb_core/src/value_store/value_bounds.rs"]
mod value_bounds;

guard!(timer_authority_matches_generation, timer_authority::matches_generation, (current: u64, captured: u64), current != captured);
guard!(run_limits_within, run_limits::within, (used: u64, limit: u64), used > limit);
guard!(run_limits_retries_within, run_limits::retries_within, (attempt: u16, retries: u16), attempt > retries.saturating_add(1));
guard!(ticket_kernel_in_bounds, ticket_kernel::in_bounds, (attempt: u16, capacity: u16), attempt == 0 || attempt > capacity);
guard!(authorization_separation_applies, authorization::separation_applies, (high_risk: bool, separation_distinct: bool), !high_risk && !separation_distinct);
guard!(run_table_has_room, run_table::has_room, (held: usize, capacity: usize), held >= capacity);
guard!(action_bounds_payload, action_bounds::payload, (size: u32, limit: u32), size > limit);
guard!(action_bounds_declared, action_bounds::declared, (slots: u16), slots == 0);
guard!(action_bounds_addressable, action_bounds::addressable, (index: u16, count: u16), index >= count);
guard!(action_bounds_reported, action_bounds::reported, (size: u32, claim: u32), size != claim);
guard!(action_bounds_incrementable, action_bounds::incrementable, (used: u64, maximum: u64), used >= maximum);
guard!(dispatch_guard_input_fits, dispatch_guard::input_fits, (actual: u32, limit: u32), actual > limit);
guard!(dispatch_guard_identity, dispatch_guard::identity, (stored: u16, requested: u16), stored != requested);
guard!(dispatch_guard_another, dispatch_guard::another, (attempt: u16, cap: u16), attempt >= cap);
guard!(dispatch_guard_permits, dispatch_guard::permits, (needs_clean: bool, clean: bool), needs_clean && !clean);
guard!(value_bounds_within, value_bounds::within, (count: usize, limit: usize), count > limit);
guard!(value_bounds_paired, value_bounds::paired, (values: usize, markers: usize), values != markers);
guard!(value_bounds_exists, value_bounds::exists, (index: usize, size: usize), index >= size);
guard!(value_bounds_budget, value_bounds::budget, (value: usize, cap: usize), value == 0 || value > cap);
guard!(value_bounds_valid_cell, value_bounds::valid_cell, (present: bool, clean: bool), !present && !clean);
guard!(limit_policy_bounded, limit_policy::bounded, (value: usize, cap: usize), value == 0 || value > cap);
guard!(limit_policy_deadline, limit_policy::deadline, (nanos: u128), nanos == 0 || nanos > 60_000_000_000);
guard!(limit_policy_on_time, limit_policy::on_time, (elapsed: u128, budget: u128), elapsed > budget);
guard!(limit_policy_fits, limit_policy::fits, (bytes: usize, cap: usize), bytes > cap);
guard!(frame_size_admitted, frame_size::admitted, (payload: usize, limit: usize), payload > limit);
guard!(frame_size_complete, frame_size::complete, (actual: usize, declared: usize), actual != declared);
guard!(trim_scope_owns_key, trim_scope::owns_key, (owner: u64, run: u64), owner != run);
guard!(digest_binding_bound_artifact, digest_binding::bound_artifact, (computed: bool, declared: bool, evidence: bool), !computed || !declared || !evidence);
guard!(digest_binding_candidate, digest_binding::candidate, (complete: bool, source: bool, declared: bool, evidence: bool), !complete || !source || !declared || !evidence);
guard!(digest_binding_newer, digest_binding::newer, (held: u64, incoming: u64), incoming <= held);
guard!(status_byte_index_status_allowed, status_byte::index_status_allowed, (custom: bool, byte: u8, first_custom: u8), custom && byte < first_custom);
guard!(payload_bound_fits_payload, payload_bound::fits_payload, (size: u32, cap: u32), size > cap);
guard!(receipt_guard_room, receipt_guard::room, (count: u32, cap: u32), count >= cap);
guard!(receipt_guard_bounded, receipt_guard::bounded, (size: usize, limit: usize), size > limit);
guard!(receipt_guard_intact, receipt_guard::intact, (input: bool, digest: bool, ordinal: u64), !input || !digest || ordinal == 0);
guard!(receipt_guard_reusable, receipt_guard::reusable, (complete: bool, equal: bool), !complete || !equal);
guard!(stage_limit_within, stage_limit::within, (attempted: u64, limit: u64), attempted > limit);
guard!(ticket_guard_in_capacity, ticket_guard::in_capacity, (run_attempt: u16, attempt: u16, capacity: u16), run_attempt == 0 || attempt == 0 || attempt > capacity);
guard!(ticket_guard_attested, ticket_guard::attested, (version: bool, generation: bool, owner: bool, size: bool, key: bool, digest: bool), !version || !generation || !owner || !size || !key || !digest);
guard!(register_policy_shape, register_policy::shape, (ins: u16, outs: u16, input: u32, output: u32, timeout: u64), ins != 1 || outs != 1 || input < 11 || output < 11 || timeout == 0 || timeout > 60_000);
guard!(register_policy_contract, register_policy::contract, (writes: bool, external: bool, key: bool, capability: bool, sized: bool), !writes || !external || !key || !capability || !sized);
guard!(register_policy_identity, register_policy::identity, (action: bool, executor: bool, version: bool, schema: bool), !action || !executor || !version || !schema);
guard!(register_policy_evidence, register_policy::evidence, (manifest: bool, tested: bool, timeout: bool, enforced: bool, recovery: bool), !manifest || !tested || !timeout || !enforced || !recovery);
guard!(register_policy_recovery, register_policy::recovery, (blocked: bool, receipt: bool, reconcile: bool), !receipt && (!blocked || reconcile));
guard!(register_policy_scoped, register_policy::scoped, (namespace: u64, key: u64, requested: u64, target: u64), namespace != requested || key != target);
guard!(pack_list_populated, pack_list::populated, (count: usize, maximum: usize), count == 0 || count > maximum);
guard!(pack_list_ordered, pack_list::ordered, (previous: u16, next: u16), previous >= next);
guard!(pack_list_complete, pack_list::complete, (count: usize, expected: usize), count != expected);
guard!(pack_list_envelope, pack_list::envelope, (policy: bool, count: usize, maximum: usize, digest: bool), !policy || !digest || count > maximum);
guard!(submission_policy_exact_grants, submission_policy::exact_grants, (required: usize, granted: usize), required != granted);
guard!(move_kernel_holds_depth, move_kernel::holds_depth, (waiting: u32, depth: u32), waiting > depth);
guard!(places_is_usable, places::is_usable, (places: usize, most: usize), places == 0 || places > most);
guard!(places_moves_on, places::moves_on, (steps: u64), steps == 0);
guard!(ticket_match_permitted, ticket_match::permitted, (attempt: u16, capacity: u16), attempt == 0 || attempt > capacity);
guard!(ticket_match_at, ticket_match::at, (actual: u16, expected: u16), actual != expected);
guard!(ticket_match_valid_key, ticket_match::valid_key, (key: u128, step: u128, legacy: u128), key != step && key != legacy);
guard!(name_rules_bounded, name_rules::bounded, (bytes: usize, limit: usize), bytes > limit);
guard!(name_rules_nonempty, name_rules::nonempty, (bytes: usize), bytes == 0);
guard!(branch_bounds_valid, branch_bounds::valid, (target: u16, count: u16), target >= count);
guard!(branch_bounds_has_previous, branch_bounds::has_previous, (branch: u16), branch == 0);
guard!(branch_bounds_append_last, branch_bounds::append_last, (list: bool, output: u16, accumulator: u16), !list || output == accumulator);
guard!(operand_bounds_fits, operand_bounds::fits, (capacity: usize, maximum: usize), capacity > maximum);
guard!(operand_bounds_room, operand_bounds::room, (len: u8, capacity: u8), len >= capacity);
guard!(operand_bounds_empty, operand_bounds::empty, (len: usize), len != 0);
guard!(operand_bounds_same_key, operand_bounds::same_key, (actual: u32, key: u32), actual != key);
guard!(operand_policy_remaining, operand_policy::remaining, (index: usize, count: usize), index >= count);
guard!(operand_policy_numeric, operand_policy::numeric, (integer: bool, float: bool), !integer && !float);
guard!(operand_policy_prompt, operand_policy::prompt, (boolean: bool), boolean);
guard!(lane_owner_prefer, lane_owner::prefer, (previous: u16, candidate: u16), previous >= candidate);
guard!(lane_owner_owns, lane_owner::owns, (end: u16, owner: u16), end != owner);
guard!(lane_owner_active, lane_owner::active, (done: usize, index: usize, entry: u16, step: u16, next: u16), done != index || step < entry || step >= next);
guard!(lane_owner_ordinary, lane_owner::ordinary, (expression: bool, recoverable: bool), !expression || !recoverable);
guard!(step_route_contracted, step_route::contracted, (count: usize), count == 0);
guard!(step_route_route_error, step_route::route_error, (action_signal: bool, wait_or_ask: bool), action_signal && !wait_or_ask);
guard!(step_route_success, step_route::success, (continued: bool, finished: bool), !continued && !finished);
guard!(step_route_retry, step_route::retry, (safe: bool, transient: bool), !safe || !transient);
guard!(nested_bounds_eligible, nested_bounds::eligible, (index: usize, join: usize, count: usize), index >= count || index == join);
guard!(nested_bounds_possible, nested_bounds::possible, (starts: usize), starts < 2);
guard!(nested_bounds_endpoints, nested_bounds::endpoints, (entry: usize, join: usize, count: usize), entry >= count || join >= count);
guard!(nested_bounds_inner, nested_bounds::inner, (step: u16, outer: u16, start: bool), step == outer || !start);
