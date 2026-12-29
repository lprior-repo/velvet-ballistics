#!/usr/bin/env bash
# Optional --native <local-rlib-dir> <dependency-dir> also exercises the exact
# vb_storage event, snapshot and error types without building dependencies.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="${KANI_HOME:-$HOME/.kani}/kani-0.69.0/bin:$PATH"
export RUSTFLAGS='--edition=2024'
kani=(kani-driver)
if command -v verify-scoped >/dev/null; then kani=(verify-scoped "$(command -v kani-driver)"); fi
version=$("${kani[@]}" --version)
grep -Fxq 'Kani Rust Verifier 0.69.0 (standalone)' <<<"$version"
grep -Fxq 'CBMC 6.11.0' <<<"$version"
mkdir -p target
work=$(mktemp -d "$PWD/target/hydrate-scan.XXXXXXXX")
echo "Proof logs: $work"
src=crates/vb_storage/src
cp verification/kani/hydrate_step_scan.rs "$src/recovery/hydrate_support/dimensions.rs" "$work"
cp verification/kani/hydrate_scan_types.rs "$work/scan_types.rs"
# Extract whole declarations, not a rewritten loop or a projected event match.
sed -n '/^pub(crate) fn derive_dimensions_from_snapshot_and_tail(/,/^}/p' \
    "$src/recovery/hydrate_support/snapshot.rs" >"$work/original.rs"
sed -n '/^pub enum JournalEvent {/,/^}/p' "$src/events/event.rs" >"$work/scan_events.rs"
sed -nE '/^macro_rules! numeric_id /,/^}/p; /^numeric_id!\((RunId|EventSeq|StepIdx|SlotIdx),/p' \
    crates/vb_core/src/ids/mod.rs | sed 's/, Serialize, Deserialize,/,/' >"$work/scan_ids.rs"
if (( $# )); then
    [[ $# == 3 && $1 == --native ]]
    libs=$(realpath "$2")
    deps=$(realpath "$3")
fi
cd "$work"
harness=hydrate_step_started_scan
run() {
    timeout 120 "${kani[@]}" hydrate_step_scan.rs --exact --harness "$harness" >"$1.log" 2>&1
}
native() {
    rustc --edition 2024 --test hydrate_step_scan.rs -L "dependency=$libs" -L "dependency=$deps" \
        --extern "vb_storage=$libs/libvb_storage.rlib" --extern "vb_core=$libs/libvb_core.rlib" -o control
}
cp original.rs scan.rs
if (( $# )); then
    native
    ./control --exact original_step_started_scan | grep -F '1 passed; 0 failed'
fi
run clean
grep -Fx 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.' clean.log
sed '/^            JournalEvent::StepStarted/d; s/^            | JournalEvent::StepSucceeded/            JournalEvent::StepSucceeded/' original.rs >scan.rs
if cmp -s original.rs scan.rs; then exit 1; fi
if (( $# )); then
    native
    if ./control --exact original_step_started_scan >native.log 2>&1; then exit 1; fi
    grep -F 'assertion `left == right` failed' native.log
fi
if run omitted; then exit 1; else status=$?; fi
[[ $status == 1 ]]
grep -Fx "Verification failed for - $harness" omitted.log
grep -F 'Failed Checks: assertion failed: u32::from(count) == u32::from(hi) + 1' omitted.log
grep -F 'Failed Checks: assertion failed: matches!(result, Err(RecoveryError::FrameDimensionOverflow' omitted.log
