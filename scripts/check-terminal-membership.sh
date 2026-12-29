#!/usr/bin/env bash
# Keep the full IndexMap proofs intact. Replay the same proof bodies over
# bounded ordered storage to bound the solver cost independently of hashing.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/terminal-membership.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
src=crates/vb_runtime/src
proof=$src/verification/kani
mkdir "$work/shard"
cp "$src/shard/run_table.rs" "$work/shard/"
cp "$src/shard/types/"{runtime_state,run_aggregate}.rs "$work/"
cp verification/kani/terminal_membership.rs "$work/"
if [[ -f $src/shard/types/aggregate_admission.rs ]]; then
    cp "$src/shard/types/aggregate_admission.rs" "$work/"
    echo 'mod aggregate_admission;' >> "$work/terminal_membership.rs"
fi
sed '/^    pub(crate) fn pending_timer_len/,$d' "$src/shard/types/run_aggregate_terminal.rs" > "$work/base"
echo '}' >> "$work/base"
minimal=kani_vb4969v_terminal_membership_excludes_runtime_state_minimal
running=kani_terminal_membership_cannot_coexist_with_runtime_state
aggregate=$proof/kani_vb4969v_aggregate_invariant.rs
{
    sed -n '/^const ACTIVE_CAPACITY/,/^}/p' "$aggregate"
    echo '#[kani::proof]'
    sed -n "/^fn $minimal(/,/^}/p" "$aggregate"
    echo '#[kani::proof]'
    sed -n "/^fn $running(/,/^}/p" "$proof/kani_resume_state_machine.rs"
} > "$work/proofs.rs"
cd "$work"
export PATH="$HOME/.kani/kani-0.69.0/bin:$PATH"
cp base terminal.rs
position=kani_terminal_position_restore
for name in "$position" "$minimal" "$running"; do
    if ! kani-driver terminal_membership.rs --harness "$name" --exact --output-format terse > baseline.log 2>&1; then
        cat baseline.log >&2
        exit 1
    fi
    grep -F "Checking harness $name..." baseline.log
    grep -F 'VERIFICATION:- SUCCESSFUL' baseline.log
    if [[ $name == "$minimal" ]]; then
        grep -F '4 of 4 cover properties satisfied' baseline.log
    fi
done

# A compiler error, timeout or unrelated assertion must not count as a kill.
check_fault() {
    local method=$1 name=$2 assertion=$3 mutation=$4
    sed "$mutation" base > terminal.rs
    if kani-driver terminal_membership.rs --harness "$name" --exact --output-format terse > fault.log 2>&1; then
        echo "survived: $method" >&2
        exit 1
    fi
    grep -F 'VERIFICATION:- FAILED' fault.log && grep -F "Failed Checks: assertion failed: $assertion" fault.log || {
        tail -30 fault.log >&2
        exit 1
    }
}
check_fault runtime_state_remove "$running" 'aggregate.runtime_state_get(run).is_none()' '/self\.runtime_state_remove(run);/d'
check_fault checked_out_remove "$minimal" '!aggregate.checked_out_contains(run)' '/self\.checked_out_remove(run);/d'
check_fault append_only "$position" 'aggregate.terminal_position(first) == Some(expected)' \
    's/position.min(self.terminal_runs.len())/self.terminal_runs.len()/'
check_fault missing_clamp "$position" 'index <= self.len()' \
    's/position.min(self.terminal_runs.len())/position/'
