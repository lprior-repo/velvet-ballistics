#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
body=crates/vb_core/src/frame/transition.rs
helpers=crates/vb_core/src/proof_kernels/step_state.rs
states() {
    sed -n "/fn $1(/,/^}/p" "$helpers" | grep -oE 'StepState::[[:alnum:]_]+' | cut -d: -f3 | sort
}
variants=$(sed -n '/^pub enum StepState {/,/^}/s/^    \([[:alnum:]_]*\),$/\1/p' "$body" | sort)
terminal=$(states terminal_states)
nonterminal=$(states non_terminal_states)
classified=$(states is_terminal)
diff -u <(echo "$terminal") <(echo "$classified")
diff -u <(echo "$variants") <(printf '%s\n' "$terminal" "$nonterminal" | sort)
cargo dst inventory
