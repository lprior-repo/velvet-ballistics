#!/usr/bin/env bash
set -euo pipefail
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
cd "$(dirname "$0")/.."
root=$PWD
mkdir -p target
work=$(mktemp -d "$root/target/recovery-fold.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cp specs/tla/RecoveryFold.{tla,cfg} "$work/"
cd "$work"
diff -u - RecoveryFold.cfg <<'CONFIG'
SPECIFICATION Spec
INVARIANTS StickyRefusal ExactPosition OnlyLivePause Emit
CONFIG
run() {
    java -XX:+UseSerialGC -Xmx256m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 RecoveryFold > "$1" 2>&1
}
run good || { tail -40 good >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -Fx '43 states generated, 29 distinct states found, 0 states left on queue.' good
# Sort just the path field, so each parent precedes all of its children.
awk -f "$root/scripts/tlc-replay-rows.awk" good | LC_ALL=C sort -t'|' -k1,1 > rows
[[ $(wc -l < rows) == 28 ]]
diff -u "$root/crates/vb_runtime/tests/fixtures/checkpoint/fold.rows" rows
reject() {
    sed "$2" "$root/specs/tla/RecoveryFold.tla" > RecoveryFold.tla
    if run mutant || ! grep -F "Invariant $1 is violated" mutant || ! grep -q '^State 1:' mutant; then
        tail -30 mutant >&2
        exit 1
    fi
}
reject StickyRefusal "s/refused' = TRUE/refused' = FALSE/"
reject ExactPosition "s/applied' = cursor/applied' = 0/"
reject OnlyLivePause 's/^Publish ==.*/Publish == applied > 0 \/\\ ~refused/'
