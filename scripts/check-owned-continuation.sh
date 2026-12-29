#!/usr/bin/env bash
# TLC and targeted mutants only. Rust selector: --test owned_continuation_model
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
model=OwnedContinuation
source="$root/specs/tla/$model.tla"
fixture="$root/crates/workspace_tests/tests/fixtures/owned_continuation.txt"
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
run() (
    cd "$work/$1"
    "${runner[@]}" -workers 1 -seed 0 -fp 0 -config "$model.cfg" "$model" > tlc.log 2>&1
)
prepare() {
    mkdir "$work/$1"
    cp "$root/specs/tla/$model.cfg" "$work/$1/"
}
prepare base
cp "$source" "$work/base/"
run base || { tail -40 "$work/base/tlc.log"; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' "$work/base/tlc.log"
grep -Fx '52 states generated, 32 distinct states found, 0 states left on queue.' "$work/base/tlc.log"
awk -f "$root/scripts/tlc-replay-rows.awk" "$work/base/tlc.log" | LC_ALL=C sort -u > "$work/rows"
diff -u "$fixture" "$work/rows"
mutant() {
    prepare "$1"
    sed "$3" "$source" > "$work/$1/$model.tla"
    if run "$1"; then echo "mutant survived: $1" >&2; exit 1; fi
    grep -F "Invariant $2 is violated" "$work/$1/tlc.log" || { tail -40 "$work/$1/tlc.log"; exit 1; }
}
mutant premature_decode Preflight "s/decoded' = (fault' .*Early)/decoded' = TRUE/"
mutant accept_wrong_root Authority 's/fault \\in Late/fault = "Boundary"/'
mutant replay_finish ExactlyOnce 's/IF cut = "Before" THEN 1 ELSE 0/1/'
