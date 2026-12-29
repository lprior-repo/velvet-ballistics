#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    jar=$(realpath -e -- "$TLA2TOOLS_JAR")
    runner=(java -Xmx384m -cp "$jar" tlc2.TLC)
fi
work=$(mktemp -d -- "${TMPDIR:-/tmp}/trace-pending.XXXXXXXX")
work=$(cd -- "$work" && pwd -P)
trap 'rm -rf -- "$work"' EXIT
model=$root/specs/tla/TracePending.tla
cp "$root"/specs/tla/TracePending.{cfg,tla} "$work/"
cd "$work"
run() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 TracePending >tlc.log 2>&1
}
run || { tail -30 tlc.log >&2; exit 1; }
grep -Fxq 'Model checking completed. No error has been found.' tlc.log
grep -Fx '283 states generated, 222 distinct states found, 0 states left on queue.' tlc.log
awk -f "$root/scripts/tlc-replay-rows.awk" tlc.log | LC_ALL=C sort -u >rows
[[ $(wc -l <rows) == 60 ]]
diff -u "$root/crates/vb_runtime/tests/fixtures/trace_pending.txt" rows

mutant() {
    local property=$1 edit=$2 status=0
    sed "$edit" "$model" >TracePending.tla
    run || status=$?
    if [[ $status != 12 ]] || ! grep -Fx "Error: Invariant $property is violated." tlc.log; then
        tail -30 tlc.log >&2
        exit 1
    fi
}
mutant Selection 's/Len(taken) < limit/Len(taken) <= limit/'
mutant StableFIFO 's/Append(kept, i)/<<i>> \\o kept/'
