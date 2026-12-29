#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
export JAVA_TOOL_OPTIONS='-Xmx384m -XX:ActiveProcessorCount=2'
load() {
    model=$1
    cp "$root/specs/tla/$model".{cfg,tla} .
}
run() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 -config "$model.cfg" "$model" > log 2>&1
}
reject() {
    local rc=0
    run || rc=$?
    if [[ $rc != 13 ]] || ! grep -Fxq "Error: Temporal property $2 was violated." log ||
       ! grep -Eq 'Stuttering|Back to state' log || ! grep -Fq "$3" log; then
        echo "Missing starvation witness: $1" >&2
        tail -25 log >&2
        exit 1
    fi
    echo "Caught: $1"
}
positive() {
    run || { tail -25 log >&2; exit 1; }
    grep -F 'Finished checking temporal properties' log
    grep -F "$2 states generated, $3 distinct states found, 0 states left on queue." log
    awk -f "$root/scripts/tlc-replay-rows.awk" log | LC_ALL=C sort -u > rows
    cmp rows "$root/crates/vb_runtime/tests/fixtures/$1.txt"
}
load SharedQuota
sed -i '/^====/i Unconditional == <> (global > 0)' SharedQuota.tla
echo 'PROPERTY Unconditional' >> SharedQuota.cfg
reject 'operator leaves global capacity at zero' Unconditional 'globalLimit = 0'
load SharedQuota
positive shared_quota 84601 846
sed -i 's/SF_vars(PositiveReserve(w))/((w # "B") => SF_vars(PositiveReserve(w)))/' SharedQuota.tla
reject 'no retry for B' EventuallyReserved 'B |-> 0'
load ShardScheduler
positive shard_scheduler 3710 1585
sed -i 's/WF_vars(NormalTick(s))/((s # 2) => WF_vars(NormalTick(s)))/' ShardScheduler.tla
reject 'unticked second shard' TickAllProgress 'SubmitCommand(2)'
