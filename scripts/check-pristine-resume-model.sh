#!/usr/bin/env bash
# Check all terminal/queued/shared combinations, then discard the primary error.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to tla2tools.jar}")
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/pristine-resume.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/PristineResume.{cfg,tla} "$work/"
cd "$work"
check() {
    java -Djava.io.tmpdir="$work" -Xmx256m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 -config "$1" PristineResume
}
check PristineResume.cfg > clean.log || { cat clean.log; exit 1; }
awk -f "$root/scripts/tlc-replay-rows.awk" clean.log | LC_ALL=C sort -u > rows
diff -u "$root/crates/velvet_ballistics/tests/fixtures/pristine_resume.txt" rows
grep 'distinct states found' clean.log
sed 's/DropPrimary = FALSE/DropPrimary = TRUE/' PristineResume.cfg > mutant.cfg
if check mutant.cfg > mutant.log; then
    echo 'Lost primary error escaped detection' >&2
    exit 1
fi
grep -F 'Invariant KeepPrimary is violated' mutant.log

# A receipt must not be authorized by installing a secret that was absent.
sed -i "s/installed' = (binding = \"present\")/installed' = TRUE/" PristineResume.tla
if check PristineResume.cfg > missing.log; then
    echo 'Missing secret escaped detection' >&2
    exit 1
fi
grep -F 'Invariant SecretGate is violated' missing.log
