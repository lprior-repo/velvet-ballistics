#!/bin/bash
set -euo pipefail

WORKSPACE="/home/lewis/src/isoloated/scarlett/e8f68b0e-0662-4b83-83e6-a2e54702c0c1/velvet-ballistics"
cd "$WORKSPACE"

BINARY="target/release/deps/velvet_ballistics-ff7dadf958165636"
RUN_DIR="$WORKSPACE/evidence/benchmark-runs/c32751de-session01"
LOG_DIR="$RUN_DIR/logs"
mkdir -p "$LOG_DIR"

declare -A BASELINE_MEAN
declare -A RESULT_MEAN

# Benchmark definitions: name -> Criterion benchmark path
declare -A BENCHMARKS
BENCHMARKS["bench_engine_step_once_save_const_single_transition"]="runtime_core/bench_engine_step_once_save_const_single_transition"
BENCHMARKS["ipc_frame_decode"]="storage_ipc/ipc_frame_decode"
BENCHMARKS["engine_run_until_blocked_budget_10_small_workflow"]="runtime_core/engine_run_until_blocked_budget_10_small_workflow"

for name in "bench_engine_step_once_save_const_single_transition" "ipc_frame_decode" "engine_run_until_blocked_budget_10_small_workflow"; do
  path="${BENCHMARKS[$name]}"
  dir_name=$(basename "$path")
  group_name=$(dirname "$path")
  
  echo "=== $name ==="
  
  # Run baseline on core 14
  echo "  [baseline] core 14..."
  rm -rf "target/criterion/${group_name}/${dir_name}"*
  taskset -c 14 "$BINARY" --bench "$path" --noplot \
    --sample-size 100 --warm-up-time 3 --measurement-time 5 \
    >"$LOG_DIR/${name}-baseline.out" 2>"$LOG_DIR/${name}-baseline.err"
  
  # Extract mean from Criterion JSON
  dir=$(find "target/criterion/${group_name}" -type d -name "${dir_name};"*)
  baseline_mean=$(jq -r '.mean.point_estimate' "$dir/new/estimates.json")
  BASELINE_MEAN[$name]=$baseline_mean
  echo "    baseline mean: $baseline_mean ps"
  
  # Run candidate on core 15
  echo "  [candidate] core 15..."
  rm -rf "target/criterion/${group_name}/${dir_name}"*
  taskset -c 15 "$BINARY" --bench "$path" --noplot \
    --sample-size 100 --warm-up-time 3 --measurement-time 5 \
    >"$LOG_DIR/${name}-candidate.out" 2>"$LOG_DIR/${name}-candidate.err"
  
  # Extract mean from Criterion JSON
  dir=$(find "target/criterion/${group_name}" -type d -name "${dir_name};"*)
  result_mean=$(jq -r '.mean.point_estimate' "$dir/new/estimates.json")
  RESULT_MEAN[$name]=$result_mean
  echo "    candidate mean: $result_mean ps"
  
  # Compute delta
  delta=$(python3 -c "b=$baseline_mean; r=$result_mean; print(f'{((r-b)/b)*100:.4f}')")
  echo "    delta: $delta%"
  echo ""
done

# Write results to JSON for evidence assembly
python3 <<EOF
import json

results = {
    "benchmarks": [
        {
            "name": "bench_engine_step_once_save_const_single_transition",
            "baseline_mean": ${BASELINE_MEAN["bench_engine_step_once_save_const_single_transition"]},
            "result_mean": ${RESULT_MEAN["bench_engine_step_once_save_const_single_transition"]},
        },
        {
            "name": "ipc_frame_decode",
            "baseline_mean": ${BASELINE_MEAN["ipc_frame_decode"]},
            "result_mean": ${RESULT_MEAN["ipc_frame_decode"]},
        },
        {
            "name": "engine_run_until_blocked_budget_10_small_workflow",
            "baseline_mean": ${BASELINE_MEAN["engine_run_until_blocked_budget_10_small_workflow"]},
            "result_mean": ${RESULT_MEAN["engine_run_until_blocked_budget_10_small_workflow"]},
        }
    ]
}

with open("$RUN_DIR/measurement-results.json", "w") as f:
    json.dump(results, f, indent=2)

print("Results written to $RUN_DIR/measurement-results.json")
EOF
