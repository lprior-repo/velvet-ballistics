#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
mkdir -p target/kani-frame
log=$(mktemp "$root/target/kani-frame/result.XXXXXXXX")
symbolic=kani_step_state_transition::kani_step_state_transition_matches_contract
pairs=frame::validate_transition_exhaustive_64
retry=action::retry::retry_boundaries
CARGO_TARGET_DIR="$root/target/kani-frame/build" cargo kani --lib -p vb_core -j 1 \
    --exact --harness "$symbolic" --harness "$pairs" --harness "$retry" --default-unwind 20 --output-format regular 2>&1 | tee "$log"
awk -v symbolic="$symbolic" -v pairs="$pairs" -v retry="$retry" -f scripts/kani-frame-results.awk "$log"
