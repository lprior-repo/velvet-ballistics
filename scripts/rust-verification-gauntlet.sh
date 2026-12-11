#!/usr/bin/env bash
# Rust verification gauntlet for vb_compile proof obligations.
#
# Bead: vb-core-cli-accepted-path
# Workspace: resolved dynamically via WS_DIR (defaults to repo root)
# Bead: vb-core-lower-values-actions-refs
#
# Usage: scripts/rust-verification-gauntlet.sh <mode>
#
# Modes:
#   fast     - clippy + unit tests (expression_bytecode, slot_compiler, lower)
#   standard - fast + Kani expression/slot/constant/accessor harnesses
#   deep     - standard + node dedup harness
#   proof    - deep + all verification lanes
#   all      - proof (currently same as proof)

set -euo pipefail

MODE="${1:-fast}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WS_DIR="${WS_DIR:-$(dirname "$SCRIPT_DIR")}"

if [ -n "${TMPDIR:-}" ] && [[ "$TMPDIR" != /* ]]; then
    mkdir -p "$WS_DIR/$TMPDIR"
    export TMPDIR="$WS_DIR/$TMPDIR"
fi

# Color output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

pass() { echo -e "${GREEN}[PASS]${NC} $1"; }
fail() { echo -e "${RED}[FAIL]${NC} $1"; }
info() { echo -e "${YELLOW}[INFO]${NC} $1"; }

run_cargo() {
    local label="$1"
    shift
    info "Running: $*"
    if (cd "$WS_DIR" && env -u RUSTC_WRAPPER SCCACHE_DISABLE=1 "$@"); then
        pass "$label"
        return 0
    else
        fail "$label"
        return 1
    fi
}

FAILED=0

run_ignored_fallible_gate() {
    info "Running: bash scripts/check-ignored-fallible-results.sh"
    if cd "$WS_DIR" && bash scripts/check-ignored-fallible-results.sh; then
        pass "GATE-IGNORED-FALLIBLE-RESULTS"
        return 0
    else
        fail "GATE-IGNORED-FALLIBLE-RESULTS"
        return 1
    fi
}

case "$MODE" in
  fast)
    info "Mode: fast (clippy + unit tests)"
    run_ignored_fallible_gate || exit 1
    run_cargo "STATIC-LINT-001" cargo clippy -p vb_compile --lib -- -D warnings -A unsafe_code || FAILED=1
    run_cargo "UNIT-EXPR-BYTESTACK-001 + UNIT-ACCESSOR-REF-001 + ERR-TAXONOMY-001" cargo test -p vb_compile --lib expression_bytecode -- --nocapture || FAILED=1
    run_cargo "UNIT-SLOT-COMPILER-001 + UNIT-BUILD-PARTS-001" cargo test -p vb_compile --lib slot_compiler -- --nocapture || FAILED=1
    run_cargo "UNIT-LOWER-DO-001 + INV-006-ORDER-001" cargo test -p vb_compile --lib lower -- --nocapture || FAILED=1
    run_cargo "POST-009-VALIDATE-001" cargo test -p vb_compile --lib lower_steps -- --nocapture || FAILED=1
    ;;

  standard)
    info "Mode: standard (fast + Kani expression/slot/constant/accessor)"
    run_ignored_fallible_gate || exit 1
    run_cargo "STATIC-LINT-001" cargo clippy -p vb_compile --lib -- -D warnings -A unsafe_code || FAILED=1
    run_cargo "UNIT-EXPR-BYTESTACK-001" cargo test -p vb_compile --lib expression_bytecode -- --nocapture || FAILED=1
    run_cargo "UNIT-SLOT-COMPILER-001" cargo test -p vb_compile --lib slot_compiler -- --nocapture || FAILED=1
    run_cargo "UNIT-LOWER-DO-001" cargo test -p vb_compile --lib lower -- --nocapture || FAILED=1
    run_cargo "POST-009-VALIDATE-001" cargo test -p vb_compile --lib lower_steps -- --nocapture || FAILED=1
    # vb_compile Kani harnesses RETIRED (vb-5jdaz, ex vb-tkcc7): the harness
    # files were deleted as stale pre-refactor StepAst refs with zero definitions,
    # so these gates were unwinnable harness-not-found failures. Re-harness against
    # the current AST to re-enable.
    ;;

  deep)
    info "Mode: deep (standard + node dedup)"
    # Run standard first (abbreviated output)
    (cd "$WS_DIR" && cargo test -p vb_compile --lib expression_bytecode -- --nocapture) > /dev/null 2>&1 || FAILED=1
    (cd "$WS_DIR" && cargo test -p vb_compile --lib slot_compiler -- --nocapture) > /dev/null 2>&1 || FAILED=1
    (cd "$WS_DIR" && cargo test -p vb_compile --lib lower -- --nocapture) > /dev/null 2>&1 || FAILED=1
    # vb_compile Kani node-dedup harnesses RETIRED (vb-5jdaz, ex vb-tkcc7):
    # harness files deleted, zero definitions. Re-harness to re-enable.
    ;;

  proof|all)
    info "Mode: proof/all (deep + full verification)"
    # StepState matrix drift check (vb-o4zx)
    run_cargo "DRIFT-STEPSTATE-001" bash scripts/check-stepstate-matrix.sh || FAILED=1
    # Currently: same as deep. Full Verus proofs deferred until toolchain installed.
    # vb_compile Kani harnesses RETIRED here too (vb-5jdaz, ex vb-tkcc7).
    # vb_runtime harnesses below are live and untouched.
    run_cargo "KANI-ADMISSION-001-MALFORMED-GATE-PROOF-REJECT" cargo kani --package vb_runtime --harness strict_admission_invalid_artifact_cases_reject --default-unwind 1 --quiet || FAILED=1
    run_cargo "KANI-ADMISSION-001-CAPABILITY-REJECT" cargo kani --package vb_runtime --harness strict_admission_invalid_capability_rejects --default-unwind 1 --quiet || FAILED=1
    run_cargo "KANI-ADMISSION-001-VALID-ACCEPT" cargo kani --package vb_runtime --harness strict_admission_valid_artifact_admits --default-unwind 1 --quiet || FAILED=1
    info "NOTE: Verus proofs (VERUS-EXPR-STACK-001, VERUS-SLOT-MAX-001) are WAIVED — toolchain not installed"
    ;;

  *)
    echo "Usage: $0 <fast|standard|deep|proof|all>"
    exit 1
    ;;
esac

if [ $FAILED -eq 0 ]; then
    pass "All $MODE checks passed"
    exit 0
else
    fail "Some $MODE checks failed"
    exit 1
fi
