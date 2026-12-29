#!/usr/bin/env bash
set -euo pipefail
[[ $# -eq 0 || ( $# -eq 1 && $1 == --update-fixture ) ]] || exit 2
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
cd "$(dirname "$0")/.."
root=$PWD
mkdir -p target
work=$(mktemp -d "$root/target/checkpoint.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cp specs/tla/RunCheckpoint.{tla,cfg} "$work/"
cd "$work"
tlc_run() {
    java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 RunCheckpoint > "$1" 2>&1
}
diff -u - RunCheckpoint.cfg <<'CONFIG'
SPECIFICATION Spec
CONSTANTS
    MaxRows = 6
    Every = 2
    MaxCrashes = 2
INVARIANTS TypeOK SameAsFullReplay NeverNewerThanTheJournal DamageFallsBack
PROPERTIES Reached ShortTail BestAvailable
CONFIG
tlc_run good || { tail -40 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -F 'Finished checking temporal properties' good
grep -Fx '522339 states generated, 129902 distinct states found, 0 states left on queue.' good
awk -f "$root/scripts/tlc-replay-rows.awk" good | LC_ALL=C sort -u > rows
fixture=$root/crates/vb_runtime/tests/fixtures/checkpoint/crash.rows
for cut in Lost Whole Torn; do grep -q "^$cut|" rows; done
reject() {
    local why=$1 property=$2 edit=$3
    sed "$edit" "$root/specs/tla/RunCheckpoint.tla" > RunCheckpoint.tla
    echo "RunCheckpoint: $why"
    if tlc_run mutant || ! grep -F "$property" mutant || ! grep -q '^State 1:' mutant; then
        grep -E 'Error:|states generated' mutant | tail -6 >&2
        exit 1
    fi
}
reject 'load torn bytes' 'Invariant DamageFallsBack is violated' \
    's/c.state = "Good" \/\\ c.seq/c.state # "None" \/\\ c.seq/'
reject 'reuse an image after a journal fork' 'Invariant SameAsFullReplay is violated' \
    '/^Fits/s/ \/\\ SamePrefix(c, log)//'
reject 'choose oldest eligible image' 'BestAvailable is violated' \
    's/slots\[q\].seq <= slots\[p\].seq/slots[q].seq >= slots[p].seq/'
reject 'force full replay even with a usable image' 'BestAvailable is violated' \
    's/IF good = {}/IF TRUE/'
reject 'checkpoint before sync' 'Invariant NeverNewerThanTheJournal is violated' \
    's/n \\in 1\.\.synced/n \\in 1..Len(rows)/'
reject 'save half a step' 'Invariant SameAsFullReplay is violated' \
    's/^PausedAt(n) ==.*/PausedAt(n) == n > 0/'
reject 'skip first tail row' 'Invariant SameAsFullReplay is violated' \
    's/Fold(c.image, c.seq + 1/Fold(c.image, c.seq + 2/'
reject 'lose pending wait in image' 'Invariant SameAsFullReplay is violated' \
    's/^Image(s) ==.*/Image(s) == [s EXCEPT !.open = 0]/'
reject 'forget completed steps at commit' 'Invariant SameAsFullReplay is violated' \
    '/^    \/\\ store/ s/!\[Place\] = job\]$/![Place] = [job EXCEPT !.image.done = 0]]/'
reject 'fail to restart without an image' 'Invariant DamageFallsBack is violated' \
    's/^FullReplay ==.*/FullReplay == FALSE/'
if [[ ${1:-} == --update-fixture ]]; then cp rows "$fixture"; else diff -u "$fixture" rows; fi
