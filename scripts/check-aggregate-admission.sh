#!/usr/bin/env bash
# Verify the production admission decisions, not IndexMap or its callers.
# Then replay terminal insertion using the separate bounded storage abstraction.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/aggregate-admission.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
src=$PWD/crates/vb_runtime/src/shard/types
cp "$src/runtime_state.rs" "$work/"
printf 'include!("runtime_state.rs");\nmod aggregate_admission;\n' > "$work/admission.rs"
export PATH="$HOME/.kani/kani-0.69.0/bin:$PATH"

check_guard() (
    cd "$work"
    local name="aggregate_admission::$1" mutation=$2 assertion=$3
    local -a verify=(kani-driver admission.rs --exact --harness "$name" --output-format terse)
    cp "$src/aggregate_admission.rs" aggregate_admission.rs
    if ! "${verify[@]}" > baseline.log 2>&1 ||
        ! grep -Fxq "Checking harness $name..." baseline.log ||
        ! grep -Fxq 'VERIFICATION:- SUCCESSFUL' baseline.log ||
        ! grep -Fxq 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.' baseline.log; then
        cat baseline.log >&2
        exit 1
    fi
    sed "$mutation" "$src/aggregate_admission.rs" > aggregate_admission.rs
    if "${verify[@]}" > mutant.log 2>&1 ||
        ! grep -Fxq "Failed Checks: assertion failed: $assertion" mutant.log ||
        ! grep -Fxq "Verification failed for - $name" mutant.log ||
        ! grep -Fxq 'Complete - 0 successfully verified harnesses, 1 failures, 1 total.' mutant.log; then
        cat mutant.log >&2
        exit 1
    fi
    printf '%s verified, terminal guard removal rejected: %s\n' "$name" "$assertion"
)

check_guard kani_terminal_pending_admission 's/!terminal && member()/member()/' '!live'
check_guard kani_terminal_runtime_admission 's/if terminal() {/if false {/' 'result == Err(Rejected::Terminal)'
echo 'Admission decisions: 2 verified. Next: single-key membership and two-key positions, not full map coverage.'
scripts/check-terminal-membership.sh
