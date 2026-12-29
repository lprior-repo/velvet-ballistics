#!/usr/bin/env bash
# Regenerate only in scratch. The storage replay consumes the checked-in rows.
set -euo pipefail
[[ $# == 0 ]] || { echo "Usage: $0" >&2; exit 2; }
: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
TLA2TOOLS_JAR=$(realpath -- "$TLA2TOOLS_JAR")
[[ -f $TLA2TOOLS_JAR && -r $TLA2TOOLS_JAR ]] || { echo 'Unreadable TLC jar' >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
fixture="$root/crates/vb_storage/src/recovery/complete_scalar/driver/events/rewind.rows"
tmp=$(realpath -- "${TMPDIR:-/tmp}")
work=$(mktemp -d "$tmp/scalar-rewind.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
cp "$root"/specs/tla/ScalarRewind{.tla,.cfg,Bypass.cfg} .
export LC_ALL=C

run() {
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 -seed 0 -fp 0 \
        -config "$1.cfg" "$2" >"$1.log" 2>&1
}
reject() {
    local name=$1 model=$2 invariant=$3 path=$4 status=0
    run "$name" "$model" || status=$?
    if [[ $status != 12 ]] || ! grep -Fxq "Error: Invariant $invariant is violated." "$name.log" ||
       ! grep -Fxq "/\\ path = \"$path\"" "$name.log"; then
        echo "$name: expected $invariant at $path, TLC status $status" >&2
        tail -40 "$name.log" >&2
        exit 1
    fi
    echo "Rejected $name: $invariant at $path"
}

run ScalarRewind ScalarRewind || { tail -40 ScalarRewind.log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' ScalarRewind.log
grep -Fx '21 states generated, 21 distinct states found, 0 states left on queue.' ScalarRewind.log
awk -f "$root/scripts/tlc-replay-rows.awk" ScalarRewind.log | sort >rows
[[ $(wc -l <rows) == 20 ]]
diff -u "$fixture" rows
reject ScalarRewindBypass ScalarRewind ProvenStart FCS

# Retain the timed-out Ask charge instead of refunding it on grant.
sed 's/MODULE ScalarRewind /MODULE RetainCharge /;s/THEN charge-1/THEN charge/' ScalarRewind.tla >RetainCharge.tla
cp ScalarRewind.cfg RetainCharge.cfg
reject RetainCharge RetainCharge OneCharge FP
