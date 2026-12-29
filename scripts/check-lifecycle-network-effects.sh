#!/usr/bin/env bash
# Run from a checkout with TLC installed. Optionally pass a prebuilt
# dst_lifecycle_network test binary instead of using the focused Cargo target.
set -euo pipefail
export LC_ALL=C
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/{StepState,ControlInventory,LifecycleNetwork}.tla "$root/specs/tla/LifecycleNetwork.cfg" "$work/"
(cd "$work" && java -Xmx384m -XX:ActiveProcessorCount=2 -cp "$jar" tlc2.TLC \
    -workers 1 -seed 0 -fp 0 LifecycleNetwork) > "$work/tlc.log" || { tail -40 "$work/tlc.log" >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' "$work/tlc.log"
grep -Fx '108 states generated, 104 distinct states found, 0 states left on queue.' "$work/tlc.log"
# Temporal checks can print the same transition repeatedly. Normalize only
# complete rows, never the order or multiplicity of effects within a row.
awk -f "$root/scripts/control-inventory-rows.awk" "$work/tlc.log" | sort -u > "$work/rows"
fixture="$root/crates/workspace_tests/tests/fixtures/lifecycle_network.tsv"
diff -u "$fixture" "$work/rows"
test "$(wc -l < "$work/rows")" -eq 100
awk '$3=="Apply" || $3=="Reopen" {print $1,$2,$3}' "$work/rows" > "$work/keys"
test "$(wc -l < "$work/keys")" -eq 16
sed -n 's/^"NetworkFX \(.*\)"$/\1/p' "$work/tlc.log" | sort -u > "$work/expected"
cut -d' ' -f1-3 "$work/expected" | diff -u "$work/keys" -
selector=turmoil_lifecycle_replays_partition_delay_lost_ack_and_competition
if [[ $# -gt 1 ]]; then
    echo "usage: $0 [dst_lifecycle_network-test-binary]" >&2
    exit 2
elif [[ $# == 1 ]]; then
    "$1" --exact "$selector" --nocapture | tee "$work/test.log"
else
    (cd "$root" && cargo test --locked -p velvet-ballistics-workspace-tests \
        --test dst_lifecycle_network -- --exact "$selector" --nocapture) | tee "$work/test.log"
fi
sed -n 's/^NetworkFX //p' "$work/test.log" | sort > "$work/observed"
diff -u "$work/expected" "$work/observed"
# Active after Answer means Cancel still commits at E22. Only swap the
# append/commit pair, preserving the same action, cardinality and outcome.
sed '/^Answer E22 Apply /s/journal.append:AppendRunCancelled|journal.commit:AppendRunCancelled/journal.commit:AppendRunCancelled|journal.append:AppendRunCancelled/' \
    "$work/expected" > "$work/swapped"
if diff -u "$work/swapped" "$work/observed" > "$work/negative.diff"; then
    echo 'lifecycle network effect swap survived' >&2
    exit 1
else
    test "$?" -eq 1
fi
echo 'Matched 16 Apply/Reopen rows and rejected Answer E22 effect swap.'
