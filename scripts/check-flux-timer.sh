#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/flux-timer.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export TMPDIR=$work
suite=verification/flux/timer.rs
kernel=crates/vb_runtime/src/shard/timer_table.rs
caller=crates/vb_runtime/src/shard/fixed_timers.rs
pins=verification/verus/callers/timer_table.rs
# Fail on drift in either lookup, admission, or the arguments to placement.
grep -Fxq 'mod timer_table;' crates/vb_runtime/src/shard/mod.rs
grep -Fxq "#[path = \"$caller\"]" "$pins"
for method in get reserve positions owned_positions; do
    range="/^    .*fn $method(/,/^    }$/p"
    sed -n "$range" "$caller" > "$work/caller"
    test -s "$work/caller"
    sed -n "$range" "$pins" | cmp - "$work/caller"
done
rustc --edition 2024 -A dead_code --test "$suite" -o "$work/test"
"$work/test"
check() {
    (cd "$work" && flux --edition 2024 --crate-type lib --cfg flux -A dead_code \
        -Fsolver=z3 -Fsummary=on -Fcheck-overflow=strict -Ftimings -Fdump-fhir "$@")
}
check "$root/$suite" 2>&1 | tee "$work/direct.log"
grep -Fq '10 functions processed: 10 checked; 0 trusted; 0 ignored.' "$work/direct.log"
jq -e '[.functions[].def_path] | contains(["timer_table::places", "timer_table::may_set",
    "admitted_insert", "admitted_update"])' "$work/log/timer-timings.json" >/dev/null
cat "$work/log/timer."{timer_table-places,timer_table-may_set,admitted_insert,admitted_update}.fhir |
    diff -u verification/flux/timer.signatures -

rustc --edition 2024 scripts/dst-replace.rs -o "$work/replace"
cp --parents "$suite" "$kernel" "$work"
mutant() {
    local name=$1 from=$2 to=$3
    if [[ $from == "$existing" ]]; then
        local prefix=$'    match (entry, step) {\n'
        from=$prefix$from
        to=$prefix$to
    fi
    "$work/replace" "$kernel" "$work/$kernel" "$from" "$to"
    if check "$work/$suite" --error-format=json > "$work/$name.log" 2>&1; then
        echo "Flux accepted $name" >&2
        return 1
    fi
    jq -Rse --arg file "$kernel" --arg changed "$to" '
        split("\n") | map(fromjson?) | any(.level == "error" and
            .message == "refinement type error" and any(.spans[]?;
                .is_primary and (.file_name | endswith($file)) and
                any(.text[]?; .text | contains($changed | split("\n") | last))))' "$work/$name.log" >/dev/null || {
        cat "$work/$name.log" >&2
        return 1
    }
    echo "Flux rejected $name"
}
existing='        (Some(entry), Some(step)) => Some((entry, step, len)),'
mutant swapped_indices "$existing" '        (Some(entry), Some(step)) => Some((step, entry, len)),'
mutant replacement_resizes "$existing" '        (Some(entry), Some(step)) => Some((entry, step, entry)),'
mutant entry_only '(Some(_), None) => None' '(Some(_), None) => Some((len, len, len))'
mutant step_only '(None, Some(_)) => None' '(None, Some(_)) => Some((len, len, len))'
mutant append_no_growth 'Some((len, len, more))' 'return Some((len, len, len))'
mutant append_past_end 'Some((len, len, more))' 'return Some((more, len, more))'
mutant overflow_reuse '            None => None,' '            None => return Some((len, len, len)),'
policy='    has_timer || (used < capacity && used < places)'
mutant capacity_equality "$policy" '    has_timer || (used <= capacity && used < places)'
mutant slot_equality "$policy" '    has_timer || (used < capacity && used <= places)'
mutant replacement_requires_space "$policy" '    used < capacity && used < places'
