#!/usr/bin/env bash
# Verify the exact pool projection consumed by both Rust value-failure replays.
set -euo pipefail
export LC_ALL=C
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
: "${TLA2TOOLS_JAR:?set TLA2TOOLS_JAR to tla2tools.jar}"
TLA2TOOLS_JAR=$(realpath -e -- "$TLA2TOOLS_JAR")
work=$(mktemp -d -- "${TMPDIR:-/tmp}/value-failure.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
fixture="$root/crates/vb_runtime/tests/fixtures/value_failure.txt"
source_model="$root/specs/tla/ValueLedger.tla"
cp -- "$root/specs/tla/ValueFailure."{cfg,tla} "$source_model" "$work/"

run_tlc() {
    local label=$1 expected=$2 message=$3 status=0 log="$work/$1.log"
    (cd -- "$work" && java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 ValueFailure) >"$log" 2>&1 || status=$?
    if [[ $status != "$expected" ]] || ! grep -Fxq -- "$message" "$log"; then
        printf '%s: expected TLC exit %s and %s, got exit %s\n' "$label" "$expected" "$message" "$status" >&2
        tail -n 25 "$log" >&2
        exit 1
    fi
}

run_tlc baseline 0 'Model checking completed. No error has been found.'
grep -Fxq '11731 states generated, 2746 distinct states found, 0 states left on queue.' "$work/baseline.log"
grep '^"VBPOOL:' "$work/baseline.log" | sed 's/^"VBPOOL://; s/"$//' | sort -u >"$work/rows"
diff -u -- "$fixture" "$work/rows"
[[ $(wc -l <"$work/rows") == 16 ]]
echo 'ValueFailure: 2746 states, 16 exact pool edges'

# Only the prescribed semantic counterexample counts, never a tool failure.
sed 's/reserved - Bound/IF how = "failed" THEN reserved ELSE reserved - Bound/' \
    "$source_model" >"$work/ValueLedger.tla"
run_tlc leak-on-failure 12 'Error: Invariant NothingLeaks is violated.'
echo 'leak-on-failure: NothingLeaks caught retained bytes'

sed 's/Within(held\[r\], size, Bound)/Within(held[r], size, Limit)/' \
    "$source_model" >"$work/ValueLedger.tla"
run_tlc pool-as-run-cap 13 'Error: Action property InsertAccounting is violated.'
echo 'pool-as-run-cap: InsertAccounting caught a per-run overcommit'
