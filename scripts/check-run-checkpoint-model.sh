#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
mkdir -p target
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
work=$(mktemp -d "$root/target/checkpoint.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cp specs/tla/RunCheckpoint.{tla,cfg} "$work/"
cd "$work"
tlc_run() {
    java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 RunCheckpoint > "$1" 2>&1
}
tlc_run good || { tail -40 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -F 'Finished checking temporal properties' good
grep -Fx '522339 states generated, 129902 distinct states found, 0 states left on queue.' good
awk -f "$root/scripts/tlc-replay-rows.awk" good | LC_ALL=C sort -u > rows
fixture=$root/crates/vb_runtime/tests/fixtures/checkpoint/crash.rows
for cut in Lost Whole Torn; do grep -q "^$cut|" rows; done
sed -i 's/c.state = "Good" \/\\ c.seq/c.state # "None" \/\\ c.seq/' RunCheckpoint.tla
if tlc_run mutant; then echo 'Accepted a torn image' >&2; exit 1; fi
grep -F 'Invariant DamageFallsBack is violated' mutant
if [[ ${1:-} == --update-fixture ]]; then cp rows "$fixture"; else diff -u "$fixture" rows; fi
