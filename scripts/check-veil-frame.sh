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
bash "$lake" lean JournalCommands.lean -- -DwarningAsError=true | tee "$work/journal.log"
grep -Fxq 'Initialization must establish the invariant:' "$work/journal.log"
for obligation in doesNotThrow accepted_has_append refusal_preserves_state append_answered_target \
    append_cancelled_target resume_never_appends append_retried_target duplicate_target \
    stale_target invalid_target completed_terminal cancelled_terminal cancelled_resume_stale waiting_resume_invalid answer_reactivates; do
    test "$(grep -Ec "^ +${obligation} \.\.\. " "$work/journal.log")" = 2
done
grep -Fq 'No violation (explored 24 states)' "$work/journal.log"
awk -F '\t' '$1 == "Journal" {if (NF != 6 || $2 != "Lifecycle" || seen[$3,$4]++) exit 1; n++} END {if (n != 24) exit 1}' \
    crates/vb_runtime/tests/fixtures/control_inventory.tsv
awk -F '\t' '$1 == "Journal"' crates/vb_runtime/tests/fixtures/control_inventory.tsv | LC_ALL=C sort > "$work/journal-fixture.tsv"
grep '^Journal' "$work/journal.log" | LC_ALL=C sort > "$work/journal-observed.tsv"
test "$(wc -l < "$work/journal-observed.tsv")" = 24
diff -u "$work/journal-fixture.tsv" "$work/journal-observed.tsv"

"$work/replace-once" verification/veil/JournalCommands.lean "$work/InvalidJournalResume.lean" \
    '(requested = resume ∨ requested = retry) ∧ old = cancelled' \
    'requested = retry ∧ old = cancelled'
if bash "$lake" lean "$work/InvalidJournalResume.lean" -- -DwarningAsError=true > "$work/invalid-journal.log" 2>&1; then
    printf 'Veil accepted misclassified cancelled resume\n' >&2
    exit 1
fi
awk -v name=cancelled_resume_stale '$1 == name && $2 == "..." {action=1; next} action {if ($0 ~ /Counterexample \(WP\):/) found=1; action=0} END {exit !found}' "$work/invalid-journal.log"
grep -Fq 'Violation: safety_failure (violates: invalid_target, cancelled_resume_stale)' "$work/invalid-journal.log"
printf 'Veil rejected misclassified cancelled resume; counterexample: %s\n' "$work/invalid-journal.log"

"$work/replace-once" verification/veil/JournalCommands.lean "$work/InvalidJournalRetry.lean" \
    'requested = retry ∧ old = failed' \
    'requested = retry ∧ old = cancelled'
if bash "$lake" lean "$work/InvalidJournalRetry.lean" -- -DwarningAsError=true > "$work/invalid-journal-retry.log" 2>&1; then
    printf 'Veil accepted a retry from a cancelled lifecycle\n' >&2
    exit 1
fi
awk -v name=accepted_has_append '$1 == name && $2 == "..." {action=1; next} action {if ($0 ~ /Counterexample \(WP\):/) found=1; action=0} END {exit !found}' "$work/invalid-journal-retry.log"
grep -Fq 'Violation: safety_failure (violates: accepted_has_append, cancelled_terminal)' "$work/invalid-journal-retry.log"
printf 'Veil rejected retry from Cancelled; counterexample: %s\n' "$work/invalid-journal-retry.log"

bash "$lake" lean RuntimeOwners.lean -- -DwarningAsError=true | tee "$work/owners.log"
grep -Fxq 'Initialization must establish the invariant:' "$work/owners.log"
for obligation in doesNotThrow owner_stable refusal_preserves_state checked_out_owner_retained \
    clear_results failed_terminal_split missing_results terminal_results owned_results accepted_target; do
    test "$(grep -Ec "^ +${obligation} \.\.\. " "$work/owners.log")" = 2
done
grep -Fq 'No violation (explored 168 states)' "$work/owners.log"
awk -F '\t' '$1 == "Shard"' crates/vb_runtime/tests/fixtures/control_inventory.tsv > "$work/shard.tsv"
grep '^Shard' "$work/owners.log" | sort > "$work/observed-owners.tsv"
test "$(wc -l < "$work/observed-owners.tsv")" = 168
diff -u "$work/shard.tsv" "$work/observed-owners.tsv"
"$work/replace-once" verification/veil/RuntimeOwners.lean "$work/InvalidOwner.lean" \
    '        result := not_found' '        result := ok'
if bash "$lake" lean "$work/InvalidOwner.lean" -- -DwarningAsError=true > "$work/invalid-owner.log" 2>&1; then
    printf 'Veil accepted a write to a missing owner\n' >&2
    exit 1
fi
awk -v name=missing_results '$1 == name && $2 == "..." {action=1; next} action {if ($0 ~ /Counterexample \(WP\):/) found=1; action=0} END {exit !found}' "$work/invalid-owner.log"
grep -Fq 'Violation: safety_failure (violates: missing_results)' "$work/invalid-owner.log"
printf 'Veil rejected a write to a missing owner; counterexample: %s\n' "$work/invalid-owner.log"

bash "$lake" lean CoreSignal.lean -- -DwarningAsError=true | tee "$work/signal.log"
grep -Fxq 'Initialization must establish the invariant:' "$work/signal.log"
for obligation in doesNotThrow terminal_probe probe_after_stop terminal_target advance_once finish_path unfinished ask_suspends wait_suspends \
    action_running missing_failure secret_finish clean_finish; do
    test "$(grep -Ec "^ +${obligation} \.\.\. " "$work/signal.log")" = 2
done
grep -Fq 'No violation (explored 16 states)' "$work/signal.log"
grep -F '|' "$work/signal.log" | sort > "$work/signal.txt"
diff -u crates/vb_core/tests/fixtures/core_signal.txt "$work/signal.txt"
"$work/replace-once" verification/veil/CoreSignal.lean "$work/InvalidSecret.lean" \
    'outcome := secret_value' 'outcome := clean_value'
if bash "$lake" lean "$work/InvalidSecret.lean" -- -DwarningAsError=true > "$work/invalid-secret.log" 2>&1; then
    printf 'Veil accepted loss of finish taint\n' >&2
    exit 1
fi
awk -v name=secret_finish '$1 == name && $2 == "..." {action=1; next} action {if ($0 ~ /Counterexample \(WP\):/) found=1; action=0} END {exit !found}' "$work/invalid-secret.log"
grep -E 'Violation: safety_failure \(violates: .*secret_finish' "$work/invalid-secret.log"
printf 'Veil rejected loss of finish taint; counterexample: %s\n' "$work/invalid-secret.log"
