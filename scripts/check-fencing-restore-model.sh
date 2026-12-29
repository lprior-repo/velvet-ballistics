#!/usr/bin/env bash
# Compare retry rows and require the failed-attempt rewind control to fail.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to tla2tools.jar}")
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/fencing-restore.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/FencingRestore.{cfg,tla} "$work/"
cd "$work"
check() {
    java -Djava.io.tmpdir="$work" -Xmx256m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 -config "$1" FencingRestore
}
check FencingRestore.cfg > clean.log || { cat clean.log; exit 1; }
awk -f "$root/scripts/tlc-replay-rows.awk" clean.log | LC_ALL=C sort -u > rows
diff -u "$root/crates/vb_runtime/tests/fixtures/fencing_restore.txt" rows
grep 'distinct states found' clean.log
sed 's/Rewind = FALSE/Rewind = TRUE/' FencingRestore.cfg > mutant.cfg
if check mutant.cfg > mutant.log; then
    echo 'Fence rewind escaped detection' >&2
    exit 1
fi
grep -F 'Invariant NoReuse is violated' mutant.log
