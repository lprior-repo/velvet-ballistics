#!/usr/bin/env bash
# Keep all unwinding assertions. Each fresh set sees one insertion or none,
# so two iterations cover a match and exit. SIMD still needs 16 lanes + exit.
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
work=$(mktemp -d "$PWD/target/action-resolution.XXXXXXXX")
echo "Proof logs: $work"
proof=verification/kani/replay_proofs.rs
body=crates/vb_storage/src/recovery/types/replay/resolution.rs
cp --parents "$proof" "$body" crates/kani_support/src/lib.rs "$work"
cd "$work"
cp "$body" original.rs
run() {
    local harness=$1 log=$2 loops
    local args=("$proof" --exact --harness "$harness")
    "${kani[@]}" "${args[@]}" --only-codegen --keep-temps >"$log.codegen" 2>&1 || return 2
    local files=(verification/kani/replay_proofs__*"$harness".out)
    [[ ${#files[@]} == 1 && -f ${files[0]} ]] || return 2
    loops=$(cbmc --show-loops "${files[0]}" | awk '
        /^Loop .*hashbrown.*RawTableInner.*find(_or_find_insert_index)?_inner/ {
            print $2 "2"; n++
        }
        END { if (n != 4) exit 1 }
    ' | paste -sd,) || return 2
    timeout 600 "${kani[@]}" "${args[@]}" -Z unstable-options --cbmc-args --unwindset "$loops" >"$log" 2>&1
}
for outcome in Completed Failed; do
    harness=${outcome,,}_resolves
    cp original.rs "$body"
    run "$harness" "$harness.clean"
    grep -Fx 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.' "$harness.clean"
    sed "s/Outcome::$outcome => .*insert(key),/Outcome::$outcome => false,/" original.rs >"$body"
    if run "$harness" "$harness.mutant"; then exit 1; else status=$?; fi
    [[ $status == 1 ]]
    grep -F 'Failed Checks: assertion failed: resolved(&completed, &failed, &key)' "$harness.mutant"
    echo "$harness rejected the omitted insertion"
done
