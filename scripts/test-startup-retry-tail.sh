#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    jar=$(realpath -e "$TLA2TOOLS_JAR")
    [[ -f $jar && -r $jar ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
    runner=(java -cp "$jar" tlc2.TLC)
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root/specs/tla/"{StartupDiscovery,StartupRetryTail}.{tla,cfg} "$work"
cd "$work"
export JAVA_TOOL_OPTIONS='-Xmx384m -XX:ActiveProcessorCount=2'
run() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 -config "$1.cfg" "$1" > log 2>&1
}
positive() {
    run "$1" || { tail -25 log >&2; exit 1; }
    grep -F 'Finished checking temporal properties' log
    grep -Fx "$2 states generated, $3 distinct states found, 0 states left on queue." log
    awk -f "$root/scripts/tlc-replay-rows.awk" log | LC_ALL=C sort -u > rows
    cmp rows "$root/crates/vb_storage/tests/fixtures/$4.txt"
}
reject() {
    local rc=0
    cp "$root/specs/tla/StartupDiscovery.tla" .
    sed -i "$1" StartupDiscovery.tla
    run "${3:-StartupRetryTail}" || rc=$?
    if [[ $rc != 13 ]] || ! grep -Fxq "Error: Temporal property ${4:-RetryProgress} was violated." log ||
       ! grep -Fq 'Stuttering' log || ! grep -Fq "$2" log; then
        tail -25 log >&2
        exit 1
    fi
    echo "Caught: $1"
}
positive StartupDiscovery 968 726 startup_discovery
positive StartupRetryTail 5 4 startup_retry_tail
reject 's/WF_vars(Read)/TRUE/' 'at = 1'
reject 's/WF_vars(Finish)/TRUE/' 'at = 3'
reject 's/FinishAttempt(k) >= 2/FinishAttempt(k) >= 1/' 'TC|0|OO|K'
reject 's/WF_vars(Stop)/TRUE/' 'badKey = TRUE' StartupDiscovery Progress
