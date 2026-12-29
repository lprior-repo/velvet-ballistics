#!/usr/bin/env bash
# Check empty ingress and bounded step scans before the index-to-length proof.
set -euo pipefail
cd "$(dirname "$0")/.."
bash scripts/check-kani-hydrate-empty.sh
bash scripts/check-kani-hydrate-step-scan.sh
export PATH="${KANI_HOME:-$HOME/.kani}/kani-0.69.0/bin:$PATH"
export RUSTFLAGS='--edition=2024'
kani=(kani-driver)
if command -v verify-scoped >/dev/null; then kani=(verify-scoped "$(command -v kani-driver)"); fi
version=$("${kani[@]}" --version)
grep -Fxq 'Kani Rust Verifier 0.69.0 (standalone)' <<<"$version"
grep -Fxq 'CBMC 6.11.0' <<<"$version"
mkdir -p target
work=$(mktemp -d "$PWD/target/hydrate-dimensions.XXXXXXXX")
echo "Proof logs: $work"
cp crates/vb_storage/src/recovery/hydrate_support/dimensions.rs "$work/original.rs"
cd "$work"
harness=hydrate_snapshot_tail_dimension_bounds
run() {
    timeout 120 "${kani[@]}" dimensions.rs --exact --harness "$harness" >"$1.log" 2>&1
}
cp original.rs dimensions.rs
run clean
grep -Fx 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.' clean.log

reject() {
    local name=$1 mutation=$2 assertion=$3 status
    # Never mutate the oracle. Every case starts from the same clean source.
    sed "1,/^#\\[cfg(test)\\]/$mutation" original.rs >dimensions.rs
    if cmp -s original.rs dimensions.rs; then echo "Missing mutation: $name" >&2; exit 1; fi
    if run "$name"; then echo "Survived: $name" >&2; exit 1; else status=$?; fi
    [[ $status == 1 ]]
    grep -Fxq "Verification failed for - $harness" "$name.log"
    grep -F "Failed Checks: assertion failed: $assertion" "$name.log"
    echo "$harness rejected $name"
}
reject saturating 's/i.checked_add(1)/Some(i.saturating_add(1))/' 'result.is_none() == overflow'
reject empty_steps 's/count(max_step)?/count(max_step.or(Some(0)))?/' 'u32::from(steps) =='
reject empty_slots 's/count(max_slot)?/count(max_slot.or(Some(0)))?/' 'u32::from(slots) =='
reject empty_entry 's/min_step.unwrap_or(0)/min_step.unwrap_or(1)/' 'entry == first.unwrap_or(0)'
