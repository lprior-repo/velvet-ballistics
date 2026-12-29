#!/usr/bin/env bash
# Standalone companion to check-run-checkpoint-model.sh. No Cargo or shared target.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/checkpoint-worker.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
export TMPDIR=$work
cp specs/tla/CheckpointWorker.{tla,cfg} "$work/"
cd "$work"
run() {
    java -Djava.io.tmpdir="$work" -XX:+UseParallelGC -Xmx192m -cp "$jar" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 CheckpointWorker > "$1" 2>&1
}
diff -u - CheckpointWorker.cfg <<'CONFIG'
SPECIFICATION Spec
INVARIANTS TypeOK ExactEligibility ExactStep
CONFIG
run good || { tail -40 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -Fx '1292 states generated, 374 distinct states found, 0 states left on queue.' good
awk -f "$root/scripts/tlc-replay-rows.awk" good > edges
for name in Grow Read FenceFailure Failure Discard Oversize Store; do grep -q "^$name|" edges; done
rustc --edition 2024 "$root/specs/tla/checkpoint_worker_replay.rs" -o replay
./replay < edges
reject() {
    local why=$1 property=$2 edit=$3
    sed "$edit" "$root/specs/tla/CheckpointWorker.tla" > CheckpointWorker.tla
    if run bad || ! grep -Fq "Invariant $property is violated" bad || ! grep -q '^State 1:' bad; then
        echo "Expected $property counterexample for: $why" >&2
        tail -30 bad >&2
        exit 1
    fi
    echo "CheckpointWorker: $property rejected $why"
}
reject 'retry same failed prefix' ExactEligibility '/^Ready/s/live > attempted/live >= attempted/'
reject 'attempt counted as publication' ExactEligibility '/^Ready/s/Base + Every/attempted + Every/'
reject 'skip exact interval' ExactEligibility '/^Ready/s/live >= Base/live > Base/'
reject 'forget oversize cooldown' ExactEligibility '/^Base/cBase == saved'
reject 'extra row per turn' ExactStep '/^Limit/s/256/257/g'
reject 'chase live head during replay' ExactStep '/target\x27 = IF target/s/ELSE target/ELSE live/'
reject 'publish target rather than pause' TypeOK '/saved\x27 = IF/s/THEN pause/THEN target/'
reject 'discard latest eligible pause' ExactStep '/pause\x27 = Latest/s/Latest(cursor\x27)/0/'
reject 'charge failed write against interval' ExactStep '/large\x27 = IF/s/"Oversize"/"Failure"/'
reject 'forget fence failure' ExactStep '/attempted\x27 = IF/s/THEN live/THEN attempted/'

# Hold the TLC graph fixed and break the actual Rust implementation in isolation.
mkdir -p specs/tla
cp "$root/specs/tla/checkpoint_worker_replay.rs" specs/tla/
progress=crates/vb_runtime/src/runtime/checkpoint_worker/progress.rs
due=crates/vb_runtime/src/shard/checkpoint_due.rs
mkdir -p "$(dirname "$progress")" "$(dirname "$due")"
reject_rust() {
    local path=$1 edit=$2 why=$3
    cp "$root/$progress" "$progress"
    cp "$root/$due" "$due"
    sed "$edit" "$root/$path" > "$path"
    if cmp -s "$root/$path" "$path"; then
        echo "Rust mutant made no change: $why" >&2
        exit 1
    fi
    rustc --edition 2024 specs/tla/checkpoint_worker_replay.rs -o broken
    if ./broken < edges > bad 2>&1 || ! grep -Fq 'assertion `left == right` failed:' bad; then
        cat bad >&2
        exit 1
    fi
    echo "CheckpointWorker: Rust replay rejected $why"
}
reject_rust "$progress" 's/high_water(self.saved, self.too_large)/high_water(self.saved, self.attempted)/' 'attempt as save'
reject_rust "$due" 's/next.saturating_add(256)/next.saturating_add(255)/' 'short slice'
