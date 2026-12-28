#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/{ControlInventory,StepState,LifecycleNetwork,HandlerClosure}.{tla,cfg} "$work/"
cd "$work"
check() {
    awk 'NF {$1=$1; print}' "$1.cfg" > actual
    diff -u - actual
    java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 -config "$1.cfg" "$1" > tlc.log || { tail -50 tlc.log >&2; exit 1; }
    grep -Fx 'Model checking completed. No error has been found.' tlc.log
    grep -Fx "$2 states generated, $3 distinct states found, 0 states left on queue." tlc.log || {
        tail -12 tlc.log >&2
        exit 1
    }
    grep -F 'The depth of the complete state graph search is' tlc.log
    if [[ $1 != StepState ]]; then
        grep -Fq 'Finished checking temporal properties' tlc.log
    fi
    if [[ $# == 4 ]]; then
        awk -f "$root/scripts/control-inventory-rows.awk" tlc.log | LC_ALL=C sort -u > "$4"
    fi
}
handlers="$root/crates/vb_runtime/tests/fixtures/shard_handlers.tsv"
(cd "$root" && cargo dst handler-graph) > production.tsv
diff -u "$handlers" production.tsv
awk -f "$root/scripts/handler-graph.awk" production.tsv > ShardGraph.tla
check HandlerClosure 362 330 <<'CFG'
SPECIFICATION Spec
INVARIANTS Bound StopOnly Restricted Parents GateRegistry
PROPERTY Progress
CFG
awk -F '\t' 'BEGIN {print "ShardHandlerEdge\thandle_inspect\tstop_run"} {print}' "$handlers" |
    awk -f "$root/scripts/handler-graph.awk" > ShardGraph.tla
if java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 \
    -config HandlerClosure.cfg HandlerClosure > mutant.log ||
    ! grep -Fq 'Invariant StopOnly is violated' mutant.log; then
    tail -35 mutant.log >&2
    exit 1
fi
echo 'Killed: inspect reaches terminal mutation'
awk -F '\t' '$1 != "ShardHandlerEdge" || $3 != "via_Continuation__resume"' "$handlers" |
    awk -f "$root/scripts/handler-graph.awk" > ShardGraph.tla
if java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 \
    -config HandlerClosure.cfg HandlerClosure > mutant.log ||
    ! grep -Fq 'Invariant Restricted is violated' mutant.log; then
    tail -35 mutant.log >&2
    exit 1
fi
echo 'Killed: recovery no longer reaches continuation'
awk 'BEGIN {print "ShardGateSite\tfree__cleanup\tlegacy_clear"} {print}' "$handlers" |
    awk -f "$root/scripts/handler-graph.awk" > ShardGraph.tla
if java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 \
    -config HandlerClosure.cfg HandlerClosure > mutant.log ||
    ! grep -Fq 'Invariant GateRegistry is violated' mutant.log; then
    tail -35 mutant.log >&2
    exit 1
fi
echo 'Killed: unmodeled gate registry mutation'
check StepState 5761 512 <<'CFG'
SPECIFICATION Spec
CONSTANTS
StepId = {1, 2, 3}
INVARIANTS
TypeInvariant
TerminalStateBlocksOutwardTransitions
SucceededReentryOnlyToPending
OpenStepCanFinish
CFG
check ControlInventory 654 215 all_rows <<'CFG'
SPECIFICATION Spec
INVARIANT Typed
PROPERTY OwnershipStable TerminalStepStable MissingStepStable GuardBeforeDelivery SettledBeforeEnd DispatchProgress JournalClosed AnswerGuardStable
CFG
check LifecycleNetwork 108 104 network <<'CFG'
SPECIFICATION Spec
INVARIANT OneWinner ReplySafety
PROPERTY Drained
CFG
awk -F '\t' 'NF!=6 || seen[$1,$2]++ {exit 1} {n[$1]++} END {if(n["Answer"]!=25 || n["Cancel"]!=25 || n["AnswerRefused"]!=25 || n["CancelRefused"]!=25 || NR!=100) exit 1}' network
awk -F '\t' '$1 !~ /^Shard(Dispatch|Branch|Payload|Handler)$/' all_rows > rows
awk -F '\t' '$1 ~ /^Shard(Dispatch|Branch|Payload|Handler)$/ {
    if (seen[$1,$2,($1=="ShardHandler" ? $3 : $4)]++) exit 1
    if ($1=="ShardDispatch") handlers += 1 + ($6!="None")
    print; n[$1]++
} END {if (!n["ShardDispatch"] || !n["ShardBranch"] || n["ShardPayload"] != n["ShardDispatch"] || n["ShardHandler"] != handlers) exit 1}' all_rows > routes
awk -F '\t' 'NF!=6 || seen[$1,$2,$3,$4]++ {exit 1} {n[$1]++} END {if(n["Step"]!=128 || n["Lifecycle"]!=24 || n["Shard"]!=168 || n["Journal"]!=24 || n["AnswerGuard"]!=8 || n["HistoryGuard"]!=40 || NR!=392) exit 1}' rows
fixture="$root/crates/vb_runtime/tests/fixtures/control_inventory.tsv"
dispatch="$root/crates/vb_runtime/tests/fixtures/shard_dispatch.tsv"
link="$root/crates/workspace_tests/tests/fixtures/lifecycle_network.tsv"
case ${1:-} in
    --update-fixture) cp rows "$fixture"; cp routes "$dispatch"; cp network "$link" ;;
    '') diff -u "$fixture" rows; diff -u "$dispatch" routes; diff -u "$link" network ;;
    *) exit 2 ;;
esac
