#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
fixture=vb_runtime/tests/fixtures/checkpoint/cleanup.tsv
stage=
if (( $# )); then
    [[ $# == 2 && $1 == --stage-fixture && -d $2 ]] || exit 2
    stage=$(realpath "$2")
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$root"/specs/tla/CheckpointCleanup.{tla,cfg} "$work/"
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
cd "$work"
check() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 -config CheckpointCleanup.cfg CheckpointCleanup
}
check > log || { cat log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' log
grep -Fx '29 states generated, 23 distinct states found, 0 states left on queue.' log
awk '/^<< *"CLEANUP",/ {sub(/^<< *"CLEANUP", */, ""); sub(/ *>>$/, ""); gsub(/"/, ""); gsub(/, */, "\t"); print}' log | LC_ALL=C sort -u > rows
awk -F '\t' 'NF!=5 || seen[$1,$2]++ {exit 1} END {if(NR!=6) exit 1}' rows
if [[ -z $stage ]]; then diff -u "$root/crates/$fixture" rows; fi
# Treating a failed quota release as a clean refusal must break safety.
sed -i 's/THEN "CleanupFailed" ELSE "Clean"/THEN (IF selected THEN "Clean" ELSE "CleanupFailed") ELSE "Clean"/' CheckpointCleanup.tla
if check > mutant.log; then echo 'cleanup fallthrough survived' >&2; exit 1; fi
grep -qF 'Invariant CleanBeforeRetry is violated' mutant.log || { cat mutant.log >&2; exit 1; }
echo 'Rejected On-mode cleanup fallthrough mutant'
# Returning the original install refusal also loses the cleanup error, even
# when the runtime correctly refrains from trying full replay.
sed 's/THEN "CleanupFailed" ELSE "Clean"/THEN "Refused" ELSE "Clean"/' \
    "$root/specs/tla/CheckpointCleanup.tla" > CheckpointCleanup.tla
if check > masked.log; then echo 'masked cleanup error survived' >&2; exit 1; fi
grep -qF 'Invariant FailureStops is violated' masked.log || { cat masked.log >&2; exit 1; }
echo 'Rejected masked cleanup error mutant'
if [[ -n $stage ]]; then
    mkdir -p "$stage/$(dirname "$fixture")"
    cp rows "$stage/$fixture"
fi
