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
args=(--edition 2024 --crate-type lib --cfg flux -A dead_code -Fsolver=z3 -Fsummary=on
    -Ftimings -Fdump-fhir)
check() {
    (cd "$work" && flux "${args[@]}" --out-dir "$work" "$@")
}
check "$root/verification/flux/guards.rs" 2>&1 | tee "$work/baseline.log"
sed -E $'s/\x1b\\[[0-9;]*m//g' "$work/baseline.log" | grep -E '^summary\. [1-9][0-9]* functions processed: [1-9][0-9]* checked; 0 trusted; 0 ignored\.' > /dev/null
jq -e '[.functions[].def_path] | contains(["budget::capped", "dimension::fits", "timer_authority::matches_generation", "retry::valid_ticket", "retry::can_advance", "rearm_bounds::owns_failure", "rearm_bounds::advances", "parallel_capacity::within_limit"])' "$work/log/guards-timings.json" > /dev/null
grep -Fxq 'fn(u64[requested], u64[available]) -> bool[(requested <= available)]' "$work/log/guards.dimension-fits.fhir"
grep -Fxq 'fn(u64[current], u64[captured]) -> bool[(current == captured)]' "$work/log/guards.timer_authority-matches_generation.fhir"
mkdir -p "$work/$(dirname "$dim")" "$work/$(dirname "$timer")" "$work/$(dirname "$retry")" "$work/verification/flux"
mkdir -p "$work/$(dirname "$budget")"
cp "$budget" "$work/$budget"
cp "$retry" "$work/$retry"
mkdir -p "$work/$(dirname "$rearm")"
cp "$rearm" "$work/$rearm"
cp verification/flux/guards.rs "$work/verification/flux/guards.rs"
cp "$dim" "$work/$dim"
cp "$timer" "$work/$timer"
mkdir -p "$work/$(dirname "$capacity")"
cp "$capacity" "$work/$capacity"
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
                any(.text[]?; .text | contains($changed))))' "$work/$name.log" > /dev/null || {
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
