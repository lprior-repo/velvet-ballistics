#!/usr/bin/env bash
# Mutate a disposable copy only. Fail closed on build failures and missing tests.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-frontiers.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
rustc --edition 2024 -Dwarnings scripts/dst-replace.rs -o "$work/replace-once"
cp -R crates fuzz Cargo.toml Cargo.lock rust-toolchain.toml "$work/"
cd "$work"
export CARGO_TARGET_DIR="$work/target" CARGO_BUILD_BUILD_DIR="$work/target"
export PROPTEST_CASES=512 PROPTEST_RNG_SEED=26748195 PROPTEST_DISABLE_FAILURE_PERSISTENCE=1
package=vb_runtime
suite=frontier_properties
src=crates/vb_runtime/src/shard
cp "$src/completion_watermark.rs" receipts.rs
cp "$src/timer_wheel.rs" timers.rs

run_case() {
    cargo test --locked -p "$package" --test "$suite" "$test_name" \
        -- --exact --format pretty --color never > "$1.log" 2>&1
}

baseline() {
    original=$1
    target=$src/$2.rs
    test_name=$3
    if ! run_case baseline || ! grep -Fxq "test $test_name ... ok" baseline.log ||
        ! grep -Fq 'test result: ok. 1 passed; 0 failed;' baseline.log; then
        cat baseline.log >&2
        exit 1
    fi
    echo "Baseline passed: $test_name"
}

mutate() {
    local name=$1
    ./replace-once "$original.rs" "$target" "$2" "$3"
    if run_case "$name"; then
        echo "Survived: $name" >&2
        exit 1
    fi
    if ! grep -Fxq "test $test_name ... FAILED" "$name.log" ||
       ! grep -Fq 'Test failed: assertion failed:' "$name.log" ||
       ! grep -Fq 'minimal failing input:' "$name.log"; then
        cat "$name.log" >&2
        exit 1
    fi
    cp "$original.rs" "$target"
    echo "Killed: $name"
}

baseline receipts completion_watermark receipt_histories_match_ledger
mutate wrong-owner 'actual == self.run' 'actual != self.run'
mutate accept-zero 'if seq == 0' 'if seq == 1'
mutate admit-duplicate 'self.pending.contains(&seq)' 'self.pending.contains(&0)'
mutate off-by-one-pending 'self.pending.len() >=' 'self.pending.len() >'
mutate off-by-one-waiter 'self.waiters.len() >=' 'self.waiters.len() >'
mutate duplicate-waiter 'self.waiters.contains(&seq)' 'self.waiters.contains(&0)'
mutate drained-waiter 'seq <= self.boundary || self.waiters' 'seq < self.boundary || self.waiters'
mutate skip-next 'self.boundary.checked_add(1) == Some(seq)' 'self.boundary.checked_add(2) == Some(seq)'
mutate wrong-waiter '*waiter != seq' '*waiter == seq'
mutate remove-neighbor '*candidate == seq' '*candidate != seq'

baseline receipts completion_watermark full_backlog_drains_across_last_representable_sequence
mutate leave-cascade-waiters '*waiter != next' '*waiter == next'
mutate strand-prefix 'let next = self.boundary.checked_add(1)?;' 'let next = self.boundary.checked_add(2)?;'
mutate omit-initial-receipt 'std::iter::once(seq)' 'std::iter::empty::<u64>()'

baseline timers timer_wheel timers_match_ordered_log
mutate expire-late '*bucket.key() > now' '*bucket.key() >= now'
mutate orphan-old-timer 'self.cancel(run);' 'let _ = self.get_entry(run);'
mutate reverse-ties '.or_default().push(entry)' '.or_default().insert(0, entry)'
mutate skip-generation '.checked_add(1)' '.checked_add(2)'
mutate remove-peer 'e.run != run' 'e.run == run'
mutate lose-deadline 'self.by_deadline.remove(&entry.deadline);' 'self.by_deadline.clear();'
mutate forget-expiry 'self.by_run.remove(&entry.run);' 'let _ = self.by_run.get(&entry.run);'
mutate report-wrong-cancel 'return false;' 'return true;'

package=vb_storage
suite=record_boundaries
src=crates/vb_storage/src
cp "$src/event_parity.rs" parity.rs
cp "$src/codec/payload.rs" framing.rs
cp "$src/codec/mod.rs" codec.rs
baseline parity event_parity reserved_identifiers_are_rejected_inside_valid_frames
mutate allow-zero-owner '    run != 0 && seq != u64::MAX' '    run != 1 && seq != u64::MAX'
mutate allow-reserved-sequence '    run != 0 && seq != u64::MAX && attempt' '    run != 0 && seq != 1 && attempt'
baseline framing codec/payload every_short_prefix_and_extra_suffix_is_refused
mutate short-as-extra 'Ordering::Less => Err(Refusal::Short)' 'Ordering::Less => Err(Refusal::Trailing)'
mutate extra-as-short 'Ordering::Greater => Err(Refusal::Trailing)' 'Ordering::Greater => Err(if body.len().abs_diff(len) == 1 { Refusal::Short } else { Refusal::Trailing })'
baseline codec codec/mod valid_frame_cannot_smuggle_a_second_event
mutate allow-second-event 'if !remainder.is_empty()' 'if remainder.is_empty()'

package=vb_core
suite=program_contracts
src=crates/vb_core/src/workflow
cp "$src/expr_program.rs" bytecode.rs
baseline bytecode expr_program every_prefix_matches_operand_interpreter
mutate consume-two 'ExprOp::AppendIf => effect(3, 1)' 'ExprOp::AppendIf => effect(2, 1)'
mutate no-unary-operand 'ExprOp::Unique => effect(1, 1)' 'ExprOp::Unique => effect(0, 1)'
mutate double-binary-result '_ => effect(2, 1)' '_ => effect(2, 2)'
mutate allow-empty 'match depth {
        0 => Err(CoreError::ExpressionStackUnderflow)' 'match depth {
        0 => Ok(())'
mutate lose-peak 'observe(required, depth)' 'observe(0, depth)'
baseline bytecode expr_program balanced_program_requires_the_exact_peak
mutate permit-overstatement 'stack_policy::exact(computed, max_stack)' 'stack_policy::exact(computed, max_stack) || computed < max_stack'
baseline bytecode expr_program instruction_limit_precedes_operand_errors
mutate drop-last-instruction 'fits_count(ops.len(), MAX_EXPRESSION_OPS)' 'fits_count(ops.len(), MAX_EXPRESSION_OPS - 1)'
