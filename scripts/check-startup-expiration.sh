#!/usr/bin/env bash
# VB-111: the persisted startup replay consumes exactly these TLC endings.
set -euo pipefail
export LC_ALL=C
root=$(cd "$(dirname "$0")/.." && pwd)
source_model="$root/specs/tla/StartupExpiration.tla"
fixture="$root/crates/vb_storage/tests/fixtures/startup_expiration.txt"
TLA2TOOLS_JAR=$(realpath -e -- "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to tla2tools.jar}")
[[ -f $TLA2TOOLS_JAR && -r $TLA2TOOLS_JAR ]] || exit 1
base=$(realpath -e -- "${TMPDIR:-/tmp}")
work=$(mktemp -d "$base/startup-expiration.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp "$source_model" "$root/specs/tla/StartupExpiration.cfg" .

check() {
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -seed 0 -fp 0 \
        -config StartupExpiration.cfg StartupExpiration > "$1.log" 2>&1
}

check baseline || { cat baseline.log >&2; exit 1; }
grep -Fxq 'Model checking completed. No error has been found.' baseline.log
grep -Fxq '24 states generated, 18 distinct states found, 0 states left on queue.' baseline.log
# Preserve duplicates and reject unexpected PrintT strings, not just missing cases.
awk '/^"/ { if ($0 !~ /^"[12]\|[123]\|[12]"$/) exit 1; print substr($0,2,5); n++ }
     END { if (n != 6) exit 1 }' baseline.log | sort > actual.txt
diff -u "$fixture" actual.txt

control() {
    local name=$1 transition=$2 mutation=$3 status=0
    sed "$mutation" "$source_model" > StartupExpiration.tla
    check "$name" || status=$?
    # TLC exit 12 is a safety violation, not a parse error or a deadlock.
    if [[ $status != 12 ]] || ! grep -Fxq 'Error: Invariant CorrectEnding is violated.' "$name.log" ||
        ! grep -Fq "<$transition line " "$name.log"; then
        echo "Expected CorrectEnding violation in $name at $transition" >&2
        cat "$name.log" >&2
        exit 1
    fi
    echo "$name: rejected by CorrectEnding"
}
control max-action-attempt Expire 's/Append(tail, run)/Append(tail, IF action > run THEN action ELSE run)/'
control duplicate-on-restart Restart "s|UNCHANGED <<run, action, tail>>|UNCHANGED <<run, action>> /\\\\ tail' = Append(tail, run)|"
