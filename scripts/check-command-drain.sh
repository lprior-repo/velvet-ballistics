#!/usr/bin/env bash
# Verify the exact inputs consumed by command_drain_replays_exact_capacity.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath -e -- "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to tla2tools.jar}")
work=$(mktemp -d "${TMPDIR:-/tmp}/command-drain.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/CommandDrain.{cfg,tla} "$work/"

# TLC also writes state and counterexample files relative to its working directory.
check() (
    cd "$work" || exit 1
    java -cp "$jar" -Xmx256m -Djava.io.tmpdir="$PWD" tlc2.TLC \
        -workers 1 -seed 0 -fp 0 -config CommandDrain.cfg CommandDrain
)

log="$work/clean.log"
check >"$log" 2>&1 || { cat "$log" >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' "$log"
awk -f "$root/scripts/tlc-replay-rows.awk" "$log" | LC_ALL=C sort >"$work/rows"
diff -u "$root/crates/vb_runtime/tests/fixtures/command_drain.txt" "$work/rows"
grep -F 'distinct states found' "$log"

# Each control starts from the original source. TLC status 12 is a safety error,
# not a parse error, missing JVM, timeout, or arbitrary nonzero tool status.
reject() {
    local name=$1 mutation=$2 status=0
    local log="$work/$name.log"
    sed "$mutation" "$root/specs/tla/CommandDrain.tla" >"$work/CommandDrain.tla"
    check >"$log" 2>&1 || status=$?
    if [[ $status != 12 ]] || ! grep -Fxq 'Error: Invariant Custody is violated.' "$log"; then
        echo "CommandDrain: expected Custody violation for $name, got status $status" >&2
        cat "$log" >&2
        exit 1
    fi
    echo "CommandDrain: Custody rejected $name"
}
reject skip-write-out "s/written' = written + pending/written' = written/"
reject discard-pending-row "s/pending' = 1/pending' = 0/"
