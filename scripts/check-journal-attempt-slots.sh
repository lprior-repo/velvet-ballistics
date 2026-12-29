#!/usr/bin/env bash
# Compare every TLC edge with the fixture consumed by journal_attempt_slot_edges.
set -euo pipefail
: "${TLA2TOOLS_JAR:?set TLA2TOOLS_JAR to tla2tools.jar}"
TLA2TOOLS_JAR=$(realpath -e "$TLA2TOOLS_JAR")
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/journal-attempts.XXXXXXXX")
work=$(realpath "$work")
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/JournalAttemptSlots.{cfg,tla} "$work/"
cd "$work"
run_tlc() {
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC -workers 1 "$@" JournalAttemptSlots
}
run_tlc >clean.log
grep -Fx '172 states generated, 19 distinct states found, 0 states left on queue.' clean.log
sed -n '/^<<"edge"/ {s/^<<"edge", //;s/,//g;s/>>$//;p;}' clean.log | LC_ALL=C sort >edges
[[ $(wc -l <edges) == 171 ]]
diff -u "$root/crates/vb_runtime/tests/fixtures/journal_attempt_slots.txt" edges
for fault in full wrap; do
    sed "s/\"none\"/\"$fault\"/" JournalAttemptSlots.cfg >"$fault.cfg"
    status=0
    run_tlc -config "$fault.cfg" >"$fault.log" 2>&1 || status=$?
    reason='reserve owner'
    if [[ $fault == wrap ]]; then reason='publish owner'; fi
    # TLC exit 14 alone does not establish which assertion failed.
    if [[ $status != 14 ]] || ! awk -v expected="\"$reason\"" '
        /^Error:/ {
            if ($0 == "Error: The first argument of Assert evaluated to FALSE; the second argument was:" &&
                (getline) > 0 && $0 == expected) matched = 1
            exit
        }
        END { exit !matched }
    ' "$fault.log"; then
        echo "Expected $fault to fail on $reason, got TLC status $status" >&2
        tail -40 "$fault.log" >&2
        exit 1
    fi
    echo "$fault: $reason"
done
