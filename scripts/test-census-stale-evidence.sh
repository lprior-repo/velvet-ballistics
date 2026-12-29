#!/usr/bin/env bash
# A passing, uninstrumented rebuild must not inherit an earlier replay's profile.
set -euo pipefail
source "$(dirname "$0")/census-coverage-run.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/census-stale.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
unset RUSTFLAGS LLVM_PROFILE_FILE
cat >"$work/replay.rs" <<'RS'
#[test]
fn same_selector() {
    std::fs::write(std::env::var_os("WITNESS").unwrap(), b"ran").unwrap();
}
RS
export WITNESS="$work/witness"
rustc --test -Cinstrument-coverage "$work/replay.rs" -o "$work/instrumented"
rustc --test "$work/replay.rs" -o "$work/plain"
run_replay "$work/instrumented" same_selector
[[ -s $work/run.profraw && -s $WITNESS ]]
rm "$WITNESS"
# Same libtest name, successful exit, same scratch, but no fresh coverage.
if run_replay "$work/plain" same_selector 2>"$work/rejection"; then
    echo 'accepted stale profile for an uninstrumented replay' >&2
    exit 1
fi
[[ -s $WITNESS && ! -e $work/run.profraw ]]
grep -Fxq 'test same_selector ... ok' "$work/run.log"
grep -Fxq 'same_selector did not pass exactly once with coverage' "$work/rejection"
# A subsequent real run must still be usable in that directory.
run_replay "$work/instrumented" same_selector
[[ -s $work/run.profraw ]]
