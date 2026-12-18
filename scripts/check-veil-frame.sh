#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
lake="$root/scripts/veil-lake.sh"
mkdir -p "$root/target/veil-tools"
work=$(mktemp -d "$root/target/veil-tools/frame.XXXXXXXX")
LC_ALL=C
export LC_ALL
bash "$lake" lean FrameMarks.lean -- -DwarningAsError=true | tee "$work/veil.log"
grep -Fxq 'Initialization must establish the invariant:' "$work/veil.log"
for obligation in doesNotThrow accepted_target refusal_preserves_state terminal_mark repeat_reentry missing_refusal; do
    test "$(grep -Ec "^ +${obligation} \\.\\.\\. " "$work/veil.log")" = 2
done
grep -Fq 'No violation (explored 128 states)' "$work/veil.log"
grep '^Step' "$work/veil.log" | sort > "$work/observed.tsv"
awk -F '\t' '$1 == "Step"' crates/vb_runtime/tests/fixtures/control_inventory.tsv > "$work/tlc.tsv"
diff -u "$work/tlc.tsv" "$work/observed.tsv"
rustc --edition 2024 scripts/dst-replace.rs -o "$work/replace-once"
"$work/replace-once" verification/veil/FrameMarks.lean "$work/InvalidMark.lean" \
    '(old = succeeded ∧ wanted = pending)' '(old = failed ∧ wanted = pending)'
if bash "$lake" lean "$work/InvalidMark.lean" -- -DwarningAsError=true > "$work/invalid.log" 2>&1; then
    printf 'Veil accepted invalid failure reentry\n' >&2
    exit 1
fi
for obligation in terminal_mark repeat_reentry; do
    awk -v name="$obligation" '$1 == name && $2 == "..." {action=1; next} action {if ($0 ~ /Counterexample \(WP\):/) found=1; action=0} END {exit !found}' "$work/invalid.log"
done
grep -Eq 'Violation: safety_failure \(violates: (repeat_reentry|terminal_mark)\)' "$work/invalid.log"
printf 'Veil rejected invalid failure reentry; counterexample: %s\n' "$work/invalid.log"
