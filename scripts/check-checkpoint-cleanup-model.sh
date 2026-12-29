#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$root"/verification/tla/CheckpointCleanup.{tla,cfg} "$work/"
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
grep 'states generated,' log
awk '/^<< *"CLEANUP",/ {sub(/^<< *"CLEANUP", */, ""); sub(/ *>>$/, ""); gsub(/"/, ""); gsub(/, */, "\t"); print}' log | LC_ALL=C sort -u > rows
awk -F '\t' 'NF!=5 || seen[$1,$2]++ {exit 1} END {if(NR!=6) exit 1}' rows
diff -u "$root/crates/vb_runtime/tests/fixtures/checkpoint/cleanup.tsv" rows
# Treating a failed quota release as a clean refusal must break safety.
sed -i 's/THEN "CleanupFailed" ELSE "Clean"/THEN (IF selected THEN "Clean" ELSE "CleanupFailed") ELSE "Clean"/' CheckpointCleanup.tla
if check > mutant.log; then echo 'cleanup fallthrough survived' >&2; exit 1; fi
grep -qF 'Invariant CleanBeforeRetry is violated' mutant.log || { cat mutant.log >&2; exit 1; }
echo 'Rejected On-mode cleanup fallthrough mutant'
