#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
mkdir -p target/kani-frame
log=$(mktemp "$root/target/kani-frame/result.XXXXXXXX")
symbolic=kani_step_state_transition::kani_step_state_transition_matches_contract
pairs=frame::validate_transition_exhaustive_64
retry=action::retry::retry_boundaries
rearm=frame::rearm_bounds::handler_progress
lifecycle=workflow::lifecycle::workflow_commands
associative=kani_taint_propagation::kani_join_taint_associative
monotonic=kani_taint_propagation::kani_join_taint_monotonic
CARGO_TARGET_DIR="$root/target/kani-frame/build" cargo kani --lib -p vb_core -j 1 \
    --exact --harness "$symbolic" --harness "$pairs" --harness "$retry" --harness "$rearm" \
    --harness "$associative" --harness "$monotonic" --harness "$lifecycle" --default-unwind 20 --output-format regular 2>&1 | tee "$log"
awk -v symbolic="$symbolic" -v pairs="$pairs" -v retry="$retry" -v rearm="$rearm" \
    -v lifecycle="$lifecycle" -v associative="$associative" -v monotonic="$monotonic" -f scripts/kani-frame-results.awk "$log"

flags=kani_flag_validation::differential_model_matches_production
header=kani_ipc_decode_order::kani_harness_ipc_decode_order
log=$(mktemp "$root/target/kani-frame/flags.XXXXXXXX")
CARGO_TARGET_DIR="$root/target/kani-frame/build" cargo kani --lib -p vb_ipc -j 1 \
    --exact --harness "$flags" --harness "$header" --default-unwind 20 --output-format regular 2>&1 | tee "$log"
awk -v flags="$flags" -v header="$header" -f scripts/kani-frame-results.awk "$log"
