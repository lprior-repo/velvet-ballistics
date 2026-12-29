#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
BIN_DIR="${QUALITY_BIN_DIR:-$ROOT/target/debug}"
[[ $BIN_DIR == /* ]] || BIN_DIR="$PWD/$BIN_DIR"
TIMEOUT_SECONDS="${QUALITY_TIMEOUT_SECONDS:-300}"

if ! [[ "$TIMEOUT_SECONDS" =~ ^[1-9][0-9]*$ ]]; then
    printf 'check-quality-tools: QUALITY_TIMEOUT_SECONDS must be a positive integer\n' >&2
    exit 2
fi

run_tool() {
    local name="$1"
    shift
    local binary="$BIN_DIR/$name"
    if [[ ! -x "$binary" ]]; then
        printf 'check-quality-tools: missing executable %s\n' "$binary" >&2
        return 1
    fi
    printf 'check-quality-tools: %s %s\n' "$name" "$*"
    timeout --foreground "${TIMEOUT_SECONDS}s" "$binary" "$@"
}

# These commands are bounded, read-only quality checks. Keep each invocation
# explicit so CI logs identify the tool and its contract.
run_tool quality cert-check
run_tool quality-alloc alloc-check --suite hotpath
run_tool quality-data test-plan --missing
run_tool quality-invariants forbidden-scan --crate vb_compile
run_tool quality-labs diff-test --suite strict-simulated
run_tool quality-perf perf-report --emit yaml

# Exercise the writer only against a disposable manifest, never the checkout.
probe="$(mktemp -d "${TMPDIR:-/tmp}/quality-repro.XXXXXX")"
trap 'rm -rf -- "$probe"' EXIT
(
    cd "$probe"
    mkdir -p crates/workspace_tests/tests
    printf '[package]\nname = "probe"\n' > crates/workspace_tests/Cargo.toml
    run_tool quality-repro prop-test new gate_probe
    source_file=crates/workspace_tests/tests/proptest_gate_probe.rs
    [[ -s $source_file ]]
    grep -Fq 'fn property_gate_probe(' "$source_file"
    grep -Fq 'compile_error!("write property test gate_probe before enabling it");' "$source_file"
    grep -Fxq 'name = "proptest_gate_probe"' crates/workspace_tests/Cargo.toml
)

printf 'check-quality-tools: all quality tools passed\n'
