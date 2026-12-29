#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
fixture=vb_runtime/tests/fixtures/checkpoint/run_image.rows
stage=
if (( $# )); then
    [[ $# == 2 && $1 == --stage-fixture && -d $2 ]] || exit 2
    stage=$(realpath "$2")
fi
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp "$root"/specs/tla/RunImage.{cfg,tla} .
check() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 -config RunImage.cfg RunImage
}
check > log || { tail -50 log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' log
grep -Fx '33 states generated, 23 distinct states found, 0 states left on queue.' log
awk -f "$root/scripts/tlc-replay-rows.awk" log | LC_ALL=C sort -u > rows
awk -F'|' 'NF != 2 || seen[$1]++ {exit 1} END {if (NR != 22) exit 1}' rows
if [[ -z $stage ]]; then diff -u "$root/crates/$fixture" rows; fi
mutant() {
    sed "$1" "$root/specs/tla/RunImage.tla" > RunImage.tla
    if check > mutant.log; then echo "$2 mutant survived" >&2; exit 1; fi
    grep -F "Invariant $2 is violated" mutant.log || { tail -50 mutant.log >&2; exit 1; }
}
mutant 's/Rows\[n\x27\] = "origin"/FALSE/' HeadExact
mutant 's/Append(bound, /Append(<<>>, /' PrefixExact
mutant 's/OTHER -> "Body"/OTHER -> "Loaded"/' Refusal
if [[ -n $stage ]]; then
    mkdir -p "$stage/$(dirname "$fixture")"
    cp rows "$stage/$fixture"
fi
