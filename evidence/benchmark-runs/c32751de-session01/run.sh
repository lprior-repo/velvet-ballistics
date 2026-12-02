#!/bin/bash
set -euo pipefail

# Re-measure at c32751de-session01
# Binary built at current HEAD with nightly-2026-04-28
# Same binary used for baseline and candidate (re-measurement at same commit)

WORKSPACE="/home/lewis/src/isoloated/scarlett/e8f68b0e-0662-4b83-83e6-a2e54702c0c1/velvet-ballistics"
BINARY="$WORKSPACE/target/release/deps/velvet_ballistics-ff7dadf958165636"
RUN_DIR="$WORKSPACE/evidence/benchmark-runs/c32751de-session01"
LOG_DIR="$RUN_DIR/logs"

MEASURED_COMMIT="c32751def24a6fbe37934b1faa072bc3fc6b0cdd"
CORE1=14
CORE2=15

mkdir -p "$LOG_DIR"

RUSTC_VERSION=$(rustup run nightly-2026-04-28 rustc --version)
NIGHTLY_DATE=$(rustup run nightly-2026-04-28 rustc --version | grep -oP '(\d{4}-\d{2}-\d{2})')
CPU_MODEL=$(lscpu | grep "Model name" | sed 's/.*: //')
GOVERNOR=$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)
KERNEL=$(uname -r)

echo "Measured commit: $MEASURED_COMMIT"
echo "Binary: $BINARY"
echo "Rust: $RUSTC_VERSION"
echo "CPU: $CPU_MODEL"
echo "Governor: $GOVERNOR"
echo "Kernel: $KERNEL"

# Three registered metrics
BENCHMARKS=(
  "runtime_core/bench_engine_step_once_save_const_single_transition"
  "storage_ipc/ipc_frame_decode"
  "runtime_core/engine_run_until_blocked_budget_10_small_workflow"
)

echo ""
echo "Running benchmarks (pinning to cores $CORE1 and $CORE2)..."
echo ""

for bench in "${BENCHMARKS[@]}"; do
  bench_name=$(basename "$(echo "$bench" | cut -d/ -f2)")
  group=$(echo "$bench" | cut -d/ -f1)
  full_name="${group}/${bench_name}"
  
  echo "=== $full_name ==="
  
  # Run as baseline on core 14
  echo "  [baseline] core $CORE1..."
  taskset -c $CORE1 "$BINARY" --bench "$full_name" --noplot \
    --sample-size 100 --warm-up-time 3 --measurement-time 5 \
    2>"$LOG_DIR/${bench_name}-baseline.err" \
    >"$LOG_DIR/${bench_name}-baseline.out"
  
  # Run as candidate on core 15
  echo "  [candidate] core $CORE2..."
  taskset -c $CORE2 "$BINARY" --bench "$full_name" --noplot \
    --sample-size 100 --warm-up-time 3 --measurement-time 5 \
    2>"$LOG_DIR/${bench_name}-candidate.err" \
    >"$LOG_DIR/${bench_name}-candidate.out"
  
  # Capture perf instructions for candidate
  echo "  [perf] instructions for candidate..."
  taskset -c $CORE2 perf stat -e instructions:u "$BINARY" --bench "$full_name" --noplot \
    --sample-size 10 --warm-up-time 1 --measurement-time 2 \
    2>"$LOG_DIR/${bench_name}-perf.err" \
    >"$LOG_DIR/${bench_name}-perf.out"
  
  echo "  Done."
  echo ""
done

echo "All benchmarks complete. Raw logs in $LOG_DIR"
