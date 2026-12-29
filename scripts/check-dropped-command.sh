#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
source_model=$root/specs/tla/DroppedCommand.tla
cp "$root"/specs/tla/DroppedCommand.{cfg,tla} "$work/"
cd "$work"
run() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 DroppedCommand >tlc.log 2>&1
}
run || { tail -30 tlc.log >&2; exit 1; }
grep -Fx '597 states generated, 341 distinct states found, 0 states left on queue.' tlc.log
awk -f "$root/scripts/tlc-replay-rows.awk" tlc.log | LC_ALL=C sort -u > rows
[[ $(wc -l <rows) == 256 ]]
diff -u "$root/crates/vb_runtime/tests/fixtures/dropped_command.txt" rows

mutant() {
    local invariant=$1 edit=$2 status=0
    sed "$edit" "$source_model" >DroppedCommand.tla
    run || status=$?
    if [[ $status != 12 ]] || ! grep -F "Error: Invariant $invariant is violated" tlc.log; then
        tail -30 tlc.log >&2
        exit 1
    fi
}
mutant Identity 's/latest\x27 = "-"/latest\x27 = latest/'
mutant Identity 's/latest\x27 = a/latest\x27 = "A"/'
mutant Windows 's/THEN pending ELSE/THEN Append(Tail(pending),a) ELSE/'
