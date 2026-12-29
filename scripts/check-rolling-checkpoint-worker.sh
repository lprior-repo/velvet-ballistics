#!/usr/bin/env bash
# Companion Rust replay: vb_runtime worker_round_robin_replays_rolling_turns.
set -euo pipefail
[[ $# == 0 ]] || { echo "Usage: $0" >&2; exit 2; }
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
TLA2TOOLS_JAR=$(realpath -- "$TLA2TOOLS_JAR")
[[ -f $TLA2TOOLS_JAR && -r $TLA2TOOLS_JAR ]] || { echo 'Unreadable TLC jar' >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(realpath -- "${TMPDIR:-/tmp}")
work=$(mktemp -d "$tmp/rolling-worker.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
export LC_ALL=C
cp "$root"/specs/tla/RollingCheckpoint{Worker,Pressure}.{cfg,tla} .
run() {
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -seed 0 -fp 0 \
        -config "$1.cfg" "$model" >"$1.log" 2>&1
}
reject() {
    local flag=$1 invariant=$2 turn=$3 status=0
    sed "s/$flag = FALSE/$flag = TRUE/" "$model.cfg" >"$flag.cfg"
    run "$flag" || status=$?
    if [[ $status != 12 ]] || ! grep -Fxq "Error: Invariant $invariant is violated." "$flag.log" ||
       ! grep -Fxq "/\\ turn = $turn" "$flag.log"; then
        echo "$flag: expected $invariant at turn $turn, TLC status $status" >&2
        tail -40 "$flag.log" >&2
        exit 1
    fi
    echo "Rejected $flag: $invariant at turn $turn"
}
check_trace() {
    local model=$1 count=$2 fixture=$3 states=$(( $2 + 1 ))
    run "$model" || { tail -40 "$model.log" >&2; exit 1; }
    grep -Fx 'Model checking completed. No error has been found.' "$model.log"
    grep -Fx "$states states generated, $states distinct states found, 0 states left on queue." "$model.log"
    awk -f "$root/scripts/tlc-replay-rows.awk" "$model.log" >rows
    [[ $(wc -l <rows) == "$count" ]]
    diff -u "$root/crates/vb_runtime/src/runtime_tests/$fixture.rows" rows
}
model=RollingCheckpointWorker
check_trace "$model" 21 rolling_worker
reject ResetCursor NoStarvation 7
reject ChaseHead FrozenPrefix 2
model=RollingCheckpointPressure
check_trace "$model" 15 fixtures/rolling_pressure
reject FollowGrowth WithinFence 2
reject ForgetCooldown Cooldown 9
