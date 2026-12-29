#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="${KANI_HOME:-$HOME/.kani}/kani-0.69.0/bin:$PATH" RUSTFLAGS=--edition=2024
version=$(kani-driver --version)
[[ $version == *'0.69.0'* ]] || { echo "$version" >&2; exit 1; }
root=$PWD
src=crates/vb_storage/src
entry=$src/recovery/hydrate/from_events/ingress.rs
proof=verification/kani/hydrate_empty.rs
name=hydrate_run_frame_from_events_precond_empty
grep -Fxq 'pub use ingress::hydrate_run_frame_from_events;' "$src/recovery/hydrate/from_events.rs"
grep -Fxq 'pub use from_events::hydrate_run_frame_from_events;' "$src/recovery/hydrate/mod.rs"
grep -A1 "fn $name()" "$src/verification/kani/recovery_kani.rs" | grep -Fq 'include!("empty_events.rs");'
mkdir -p target
work=$(mktemp -d "$PWD/target/hydrate-empty.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cp --parents "$entry" "$proof" "$src/recovery/types/errors.rs" "$src/verification/kani/empty_events.rs" "$work"
cd "$work"
check() {
    local rc=0
    timeout 120 kani-driver "$proof" --exact --harness "$name" --output-format terse --jobs 1 >log 2>&1 || rc=$?
    if [[ $rc != "$1" ]] || ! grep -Fxq "Checking harness $name..." log; then
        cat log >&2
        exit 1
    fi
    grep -E 'cover properties|Failed Checks|VERIFICATION:-|Complete -' log
}
check 0
grep -Fq '2 of 2 cover properties satisfied' log
grep -Fxq 'VERIFICATION:- SUCCESSFUL' log
grep -Fxq 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.' log
mutate() {
    python3 - "$root/$entry" "$entry" "$1" "$2" <<'PY'
from pathlib import Path
import sys
src, dst, before, after = sys.argv[1:]
text = Path(src).read_text()
if text.count(before) != 1:
    sys.exit('mutation anchor drift: ' + before)
Path(dst).write_text(text.replace(before, after))
PY
    echo "mutating $1 -> $2"
    check 1
    grep -Fxq 'VERIFICATION:- FAILED' log
    grep -Fxq "Failed Checks: ${3:-empty events must return NoRecoveryData for the requested run}" log
    grep -Fxq 'Complete - 0 successfully verified harnesses, 1 failures, 1 total.' log
}
mutate NoRecoveryData FrameDimensionOverflow
mutate 'run: run_id' 'run: RunId::new(0)'
mutate 'if events.is_empty()' 'if !events.is_empty()' 'empty input entered seed replay'
