#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
mkdir -p target/kani-frame
log=$(mktemp "$root/target/kani-frame/result.XXXXXXXX")
symbolic=kani_step_state_transition::kani_step_state_transition_matches_contract
dispatch=engine::run_loop::bounded_step_dispatch
budget=engine::signals::step_budget_transition
pairs=frame::validate_transition_exhaustive_64
write=frame::checked_frame_write
charge=frame::execution_charge
pc=frame::checked_pc_assignment
retry=action::retry::retry_boundaries
rearm=frame::rearm_bounds::handler_progress
lifecycle=workflow::lifecycle::workflow_commands
associative=kani_taint_propagation::kani_join_taint_associative
monotonic=kani_taint_propagation::kani_join_taint_monotonic
CARGO_TARGET_DIR="$root/target/kani-frame/build" scripts/kani-checked.sh --lib -p vb_core -j 1 \
    --exact --harness "$symbolic" --harness "$pairs" --harness "$write" --harness "$budget" --harness "$dispatch" --harness "$retry" --harness "$rearm" \
    --harness "$charge" --harness "$pc" --harness "$associative" --harness "$monotonic" --harness "$lifecycle" --default-unwind 20 --output-format regular 2>&1 | tee "$log"
awk -v symbolic="$symbolic" -v pairs="$pairs" -v write="$write" -v budget="$budget" -v dispatch="$dispatch" -v retry="$retry" -v rearm="$rearm" \
    -v charge="$charge" -v pc="$pc" -v lifecycle="$lifecycle" -v associative="$associative" -v monotonic="$monotonic" -f scripts/kani-frame-results.awk "$log"

capacity=bounded::capacity_contract
flags=kani_flag_validation::differential_model_matches_production
header=kani_ipc_decode_order::kani_harness_ipc_decode_order
log=$(mktemp "$root/target/kani-frame/flags.XXXXXXXX")
CARGO_TARGET_DIR="$root/target/kani-frame/build" scripts/kani-checked.sh --lib -p vb_ipc -j 1 \
    --exact --harness "$capacity" --harness "$flags" --harness "$header" --default-unwind 20 --output-format regular 2>&1 | tee "$log"
awk -v capacity="$capacity" -v flags="$flags" -v header="$header" -f scripts/kani-frame-results.awk "$log"

decode=codec::payload::kani_harness_digest_before_postcard
log=$(mktemp "$root/target/kani-frame/decode.XXXXXXXX")
CARGO_TARGET_DIR="$root/target/kani-frame/build" scripts/kani-checked.sh --lib -p vb_storage -j 1 \
    --exact --harness "$decode" --output-format regular 2>&1 | tee "$log"
awk -v decode="$decode" -f scripts/kani-frame-results.awk "$log"
