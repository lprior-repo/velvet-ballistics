#!/bin/bash
set -euo pipefail

WORKSPACE="$(cd "$(dirname "$0")/../../.." && pwd)"
cd "$WORKSPACE"

BINARY="target/release/deps/velvet_ballistics-ff7dadf958165636"
RUN_DIR="$WORKSPACE/evidence/benchmark-runs/c32751de-session01"
RUNS_DIR="$RUN_DIR/runs"
LOG_DIR="$RUN_DIR/logs"
PERF_DIR="$RUN_DIR/perf"
HEAP_DIR="$RUN_DIR/heaptrack"
mkdir -p "$RUNS_DIR" "$LOG_DIR" "$PERF_DIR" "$HEAP_DIR"

MEASURED_COMMIT="c32751def24a6fbe37934b1faa072bc3fc6b0cdd"

# Interleaved A/B rounds: 3 A + 3 B = 6 total per benchmark
# For the unstable small workflow benchmark, we run 5 A + 5 B = 10 total
CORE_A=14
CORE_B=15

# Benchmark definitions: name -> path, rounds (A+B pairs)
declare -A BENCH_PATHS
BENCH_PATHS["bench_engine_step_once_save_const_single_transition"]="runtime_core/bench_engine_step_once_save_const_single_transition"
BENCH_PATHS["ipc_frame_decode"]="storage_ipc/ipc_frame_decode"
BENCH_PATHS["engine_run_until_blocked_budget_10_small_workflow"]="runtime_core/engine_run_until_blocked_budget_10_small_workflow"

declare -A BENCH_ROUNDS
BENCH_ROUNDS["bench_engine_step_once_save_const_single_transition"]=3
BENCH_ROUNDS["ipc_frame_decode"]=3
BENCH_ROUNDS["engine_run_until_blocked_budget_10_small_workflow"]=5

for name in "bench_engine_step_once_save_const_single_transition" "ipc_frame_decode" "engine_run_until_blocked_budget_10_small_workflow"; do
  path="${BENCH_PATHS[$name]}"
  rounds="${BENCH_ROUNDS[$name]}"
  bench_dir="$RUNS_DIR/$name"
  mkdir -p "$bench_dir"
  
  echo "=== $name ($((rounds * 2)) interleaved rounds) ==="
  
  for i in $(seq 1 $rounds); do
    # Run A on core 14
    run_id="A$i"
    echo "  Round $i [$run_id] core $CORE_A..."
    
    rm -rf "target/criterion/${path%%/*}/${path#*/}"*
    
    taskset -c $CORE_A "$BINARY" --bench "$path" --noplot \
      --sample-size 100 --warm-up-time 3 --measurement-time 5 \
      >"$LOG_DIR/${name}-${run_id}.out" 2>"$LOG_DIR/${name}-${run_id}.err"
    
    criterion_dir=$(find "target/criterion/${path%%/*}" -type d -name "${path#*/};"* | head -1)
    
    if [ -n "$criterion_dir" ]; then
      cp "$criterion_dir/new/estimates.json" "$bench_dir/${run_id}-estimates.json"
      cp "$criterion_dir/new/sample.json" "$bench_dir/${run_id}-sample.json"
      cp "$criterion_dir/new/tukey.json" "$bench_dir/${run_id}-tukey.json"
      cp "$criterion_dir/new/benchmark.json" "$bench_dir/${run_id}-benchmark.json"
      
      mean=$(jq -r '.mean.point_estimate' "$bench_dir/${run_id}-estimates.json")
      echo "    mean: $mean ps"
    else
      echo "    ERROR: could not find Criterion output directory"
    fi
    
    # Run B on core 15
    run_id="B$i"
    echo "  Round $i [$run_id] core $CORE_B..."
    
    rm -rf "target/criterion/${path%%/*}/${path#*/}"*
    
    taskset -c $CORE_B "$BINARY" --bench "$path" --noplot \
      --sample-size 100 --warm-up-time 3 --measurement-time 5 \
      >"$LOG_DIR/${name}-${run_id}.out" 2>"$LOG_DIR/${name}-${run_id}.err"
    
    criterion_dir=$(find "target/criterion/${path%%/*}" -type d -name "${path#*/};"* | head -1)
    
    if [ -n "$criterion_dir" ]; then
      cp "$criterion_dir/new/estimates.json" "$bench_dir/${run_id}-estimates.json"
      cp "$criterion_dir/new/sample.json" "$bench_dir/${run_id}-sample.json"
      cp "$criterion_dir/new/tukey.json" "$bench_dir/${run_id}-tukey.json"
      cp "$criterion_dir/new/benchmark.json" "$bench_dir/${run_id}-benchmark.json"
      
      mean=$(jq -r '.mean.point_estimate' "$bench_dir/${run_id}-estimates.json")
      echo "    mean: $mean ps"
    else
      echo "    ERROR: could not find Criterion output directory"
    fi
  done
  
  echo "  Done."
  echo ""
done

echo "All benchmark runs complete."
echo "Computing aggregated means..."

python3 <<PYEOF
import json
import os

RUNS_DIR = "$RUNS_DIR"
RUN_DIR = "$RUN_DIR"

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
    
    for f in os.listdir(bench_dir):
        if f.startswith("A") and f.endswith("-estimates.json"):
            with open(os.path.join(bench_dir, f)) as fh:
                data = json.load(fh)
                a_means.append(data["mean"]["point_estimate"])
    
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

with open(os.path.join(RUN_DIR, "aggregated-means.json"), "w") as f:
    json.dump(results, f, indent=2)

print(f"\nAggregated means written to {RUN_DIR}/aggregated-means.json")
PYEOF
