#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
work="$(mktemp -d "${TMPDIR:-/tmp}/check-quality-tools.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/bin" "$work/scratch"
export QUALITY_BIN_DIR="$work/bin" QUALITY_TEST_LOG="$work/invocations" QUALITY_TIMEOUT_SECONDS=2
export TMPDIR="$work/scratch"

for name in quality quality-alloc quality-data quality-invariants quality-labs quality-perf quality-repro; do
    cat >"$work/bin/$name" <<'STUB'
#!/usr/bin/env bash
set -eu
name="$(basename "$0")"
printf '%s\t%s\n' "$name" "$*" >>"$QUALITY_TEST_LOG"
if [[ ${FAIL_TOOL:-} == "$name" ]]; then exit 17; fi
if [[ $name == quality-repro ]]; then
    [[ $PWD == "$TMPDIR"/* ]] || exit 18
    if [[ ${EMPTY_REPRO:-0} == 0 ]]; then
        file=crates/workspace_tests/tests/proptest_gate_probe.rs
        printf 'fn property_gate_probe() {\n' > "$file"
        if [[ ${NO_GUARD:-0} == 0 ]]; then
            printf 'compile_error!("write property test gate_probe before enabling it");\n' >> "$file"
        fi
        printf '}\n' >> "$file"
        printf 'name = "proptest_gate_probe"\n' >> crates/workspace_tests/Cargo.toml
    fi
fi
STUB
    chmod +x "$work/bin/$name"
done

gate="$ROOT/scripts/check-quality-tools.sh"
bash "$gate" >"$work/output"
cat >"$work/expected" <<'EXPECTED'
quality	cert-check
quality-alloc	alloc-check --suite hotpath
quality-data	test-plan --missing
quality-invariants	forbidden-scan --crate vb_compile
quality-labs	diff-test --suite strict-simulated
quality-perf	perf-report --emit yaml
quality-repro	prop-test new gate_probe
EXPECTED

diff -u "$work/expected" "$QUALITY_TEST_LOG"
grep -Fq 'check-quality-tools: all quality tools passed' "$work/output"

reject() {
    local expected="$1" status=0
    shift
    env "$@" bash "$gate" >"$work/output" 2>&1 || status=$?
    [[ $status == "$expected" ]] || { cat "$work/output" >&2; exit 1; }
    if grep -Fq 'all quality tools passed' "$work/output"; then exit 1; fi
    [[ -z $(ls -A "$TMPDIR") ]]
}
reject 17 FAIL_TOOL=quality-data
reject 17 FAIL_TOOL=quality-repro
reject 1 EMPTY_REPRO=1
reject 1 NO_GUARD=1
reject 2 QUALITY_TIMEOUT_SECONDS=0
chmod -x "$work/bin/quality-labs"
reject 1
grep -Fq 'missing executable' "$work/output"
printf 'check-quality-tools self-test: passed\n'
