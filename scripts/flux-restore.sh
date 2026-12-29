# Sourced from check-flux-guards.sh during the direct transition pass.
# Keep transfer checks on the same reviewed production callers as Verus.
restore=crates/vb_runtime/src/recovery/full
range=$restore/boundary_range.rs
pending=$restore/pending/pending_authority.rs

check_restore_caller() {
    local pin=$1 file=$2 signature=$3
    local source="verification/verus/callers/$pin.rs"
    grep -Fxq "#[path = \"$file\"]" "$source" || return 1
    sed -n "/^    $signature(/,/^    }$/p" "$source" | sed 's/^    //' > "$work/$pin.expected"
    sed -n "/^$signature(/,/^}$/p" "$file" > "$work/$pin.actual"
    test -s "$work/$pin.expected" && cmp "$work/$pin.expected" "$work/$pin.actual"
}
check_restore_caller boundary_range "$restore.rs" 'fn mark_pending_action_range'
check_restore_caller pending_authority "$restore/pending/validate.rs" 'pub(super) fn validate_pending_action_ticket_event'
grep -Fxq 'mod boundary_range;' "$restore.rs"
grep -Fxq 'mod pending_authority;' "$restore/pending.rs"
grep -Fxq 'use vb_core::action::retry;' "$restore/pending.rs"
grep -Fxq 'pub mod retry;' crates/vb_core/src/action.rs
jq -e '[.functions[].def_path] | contains(["boundary_range::blocked_at", "boundary_range::blocked", "retry::valid_ticket", "pending_authority::permits"])' "$work/log/transitions-timings.json" >/dev/null
grep -Fxq 'fn(bool[prior], u64[seq], u64[first], u64[last]) -> bool[(prior || !((first <= seq) && (seq <= last)))]' "$work/log/transitions.boundary_range-blocked_at.fhir"
grep -Fxq 'fn(bool[prior], Option<u64>[present], u64[first], u64[last]) -> {b:_. bool[b] | (((!prior || b) && (present || (b == prior))) && ((!present || (first <= last)) || b))}' "$work/log/transitions.boundary_range-blocked.fhir"
grep -Fxq 'fn(u16[ticket], u16[limit]) -> bool[((0 < ticket) && (ticket <= limit))]' "$work/log/transitions.retry-valid_ticket.fhir"
grep -Fxq 'fn(u64[expected], u64[row], u64[ticket], u16[run_attempt], u16[attempt], u16[capacity]) -> bool[(((((expected == ticket) && (expected == row)) && (run_attempt > 0)) && (0 < attempt)) && (attempt <= capacity))]' "$work/log/transitions.pending_authority-permits.fhir"

mutant "$range" '    prior || seq < first || seq > last' '    prior || seq <= first || seq > last' restore_exclude_first
mutant "$range" '    prior || seq < first || seq > last' '    prior || seq < first' restore_past_last
mutant "$range" '        None => prior,' '        None => false,' restore_missing_erases_refusal
mutant "$range" '        Some(seq) => blocked_at(prior, seq, first, last),' '        Some(seq) => blocked_at(false, seq, first, last),' restore_present_erases_refusal
mutant "$range" '        Some(seq) => blocked_at(prior, seq, first, last),' '        Some(seq) => blocked_at(prior, seq, last, first),' restore_reversed_range
owner='    expected == row && row == ticket && run_attempt != 0 && issued'
mutant "$pending" "$owner" '    expected == row && run_attempt != 0 && issued' restore_foreign_ticket
mutant "$pending" "$owner" '    expected == ticket && run_attempt != 0 && issued' restore_foreign_row
mutant "$pending" "$owner" '    expected == row && row == ticket && issued' restore_zero_run_attempt
mutant "$pending" "$owner" '    expected == row && row == ticket && run_attempt != 0' restore_unissued_ticket
mutant "$pending" "$owner" '    expected == row && row == ticket && run_attempt != 0 && super::retry::valid_ticket(capacity, attempt)' restore_swapped_capacity
