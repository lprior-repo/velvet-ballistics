#!/bin/bash
set -euo pipefail

WORKSPACE="/home/lewis/src/isoloated/scarlett/e8f68b0e-0662-4b83-83e6-a2e54702c0c1/velvet-ballistics"
cd "$WORKSPACE"

BINARY="target/release/deps/velvet_ballistics-ff7dadf958165636"
RUN_DIR="$WORKSPACE/evidence/benchmark-runs/c32751de-session01"
RUNS_DIR="$RUN_DIR/runs"
LOG_DIR="$RUN_DIR/logs"
mkdir -p "$RUNS_DIR" "$LOG_DIR"

MEASURED_COMMIT="c32751def24a6fbe37934b1faa072bc3fc6b0cdd"

# 6 interleaved A/B rounds per benchmark
ROUNDS=3  # 3 A + 3 B = 6 total per benchmark
CORE_A=14
CORE_B=15

# Benchmark definitions
declare -A BENCHES
BENCHES["bench_engine_step_once_save_const_single_transition"]="runtime_core/bench_engine_step_once_save_const_single_transition"
BENCHES["ipc_frame_decode"]="storage_ipc/ipc_frame_decode"
BENCHES["engine_run_until_blocked_budget_10_small_workflow"]="runtime_core/engine_run_until_blocked_budget_10_small_workflow"

for name in "bench_engine_step_once_save_const_single_transition" "ipc_frame_decode" "engine_run_until_blocked_budget_10_small_workflow"; do
  path="${BENCHES[$name]}"
  bench_dir="$RUNS_DIR/$name"
  mkdir -p "$bench_dir"
  
  echo "=== $name (6 interleaved rounds) ==="
  
  for round in 1 2 3 4 5 6; do
    if [ $((round % 2)) -eq 1 ]; then
      # Odd rounds: run A on core 14
      run_id="A$((round/2 + 1))"
      core=$CORE_A
      label="A"
    else
      # Even rounds: run B on core 15
      run_id="B$((round/2))"
      core=$CORE_B
      label="B"
    fi
    
    echo "  Round $round [$label] core $core..."
    
    rm -rf "target/criterion/${path%%/*}/${path#*/}"*
    
    taskset -c $core "$BINARY" --bench "$path" --noplot \
      --sample-size 100 --warm-up-time 3 --measurement-time 5 \
      >"$LOG_DIR/${name}-${run_id}.out" 2>"$LOG_DIR/${name}-${run_id}.err"
    
    # Find the Criterion output directory
    criterion_dir=$(find "target/criterion/${path%%/*}" -type d -name "${path#*/};"* | head -1)
    
    if [ -n "$criterion_dir" ]; then
      # Copy estimates and sample
      cp "$criterion_dir/new/estimates.json" "$bench_dir/${run_id}-estimates.json"
      cp "$criterion_dir/new/sample.json" "$bench_dir/${run_id}-sample.json"
      cp "$criterion_dir/new/tukey.json" "$bench_dir/${run_id}-tukey.json"
      cp "$criterion_dir/new/benchmark.json" "$bench_dir/${run_id}-benchmark.json"
      
      # Extract mean
      mean=$(jq -r '.mean.point_estimate' "$bench_dir/${run_id}-estimates.json")
      echo "    mean: $mean ps"
    else
      echo "    ERROR: could not find Criterion output directory"
    fi
  done
  
  echo "  Done."
  echo ""
done

echo "All benchmarks complete. Computing aggregated means..."

# Compute mean of A runs vs mean of B runs for each benchmark
python3 <<PYEOF
import json
import os

RUNS_DIR = "$RUNS_DIR"

benchmarks = {
    "bench_engine_step_once_save_const_single_transition": {"threshold": 3.0, "unit": "picoseconds"},
    "ipc_frame_decode": {"threshold": 5.0, "unit": "picoseconds"},
    "engine_run_until_blocked_budget_10_small_workflow": {"threshold": 3.0, "unit": "picoseconds"},
}

results = {}

for name, info in benchmarks.items():
    bench_dir = os.path.join(RUNS_DIR, name)
    
    a_means = []
    b_means = []
    
    # Collect A run means
    for f in os.listdir(bench_dir):
        if f.startswith("A") and f.endswith("-estimates.json"):
            with open(os.path.join(bench_dir, f)) as fh:
                data = json.load(fh)
                a_means.append(data["mean"]["point_estimate"])
    
    # Collect B run means
    for f in os.listdir(bench_dir):
        if f.startswith("B") and f.endswith("-estimates.json"):
            with open(os.path.join(bench_dir, f)) as fh:
                data = json.load(fh)
                b_means.append(data["mean"]["point_estimate"])
    
    mean_a = sum(a_means) / len(a_means)
    mean_b = sum(b_means) / len(b_means)
    delta_pct = ((mean_b - mean_a) / mean_a) * 100.0
    
    print(f"  {name}: A_mean={mean_a:.6f} ps, B_mean={mean_b:.6f} ps, delta={delta_pct:+.4f}% (threshold: {info['threshold']}%)")
    
    results[name] = {
        "a_mean": mean_a,
        "b_mean": mean_b,
        "delta_pct": delta_pct,
        "a_run_count": len(a_means),
        "b_run_count": len(b_means),
        "threshold_pct": info["threshold"],
        "unit": info["unit"],
    }

with open("$RUN_DIR/aggregated-means.json", "w") as f:
    json.dump(results, f, indent=2)

print(f"\nAggregated means written to $RUN_DIR/aggregated-means.json")
PYEOF
