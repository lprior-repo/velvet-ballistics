#!/usr/bin/env bash
# Compare every TLC edge with the fixture consumed by journal_attempt_slot_edges.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
mkdir -p target
work=$(mktemp -d "$root/target/attempts.XXXXXXXX")
cp specs/tla/JournalAttemptSlots.{cfg,tla} "$work/"
cd "$work"
tlc -workers 1 JournalAttemptSlots >clean.log
grep -F '19 distinct states found' clean.log
sed -n '/^<<"edge"/ {s/^<<"edge", //;s/,//g;s/>>$//;p;}' clean.log | LC_ALL=C sort >edges
diff -u "$root/crates/vb_runtime/tests/fixtures/journal_attempt_slots.txt" edges
for fault in full wrap; do
    sed "s/\"none\"/\"$fault\"/" JournalAttemptSlots.cfg >"$fault.cfg"
    if tlc -workers 1 -config "$fault.cfg" JournalAttemptSlots >"$fault.log" 2>&1; then
        echo "survived: $fault" >&2
        exit 1
    fi
    reason='reserve owner'
    if [[ $fault == wrap ]]; then reason='publish owner'; fi
    grep -Fx "\"$reason\"" "$fault.log"
done
