#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
work="$(mktemp -d "${TMPDIR:-/tmp}/check-quality-tools.XXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/bin"

for name in quality quality-alloc quality-data quality-invariants quality-labs quality-perf; do
    cat >"$work/bin/$name" <<'EOF'
#!/usr/bin/env bash
printf '%s\t%s\n' "$(basename "$0")" "$*" >>"$QUALITY_TEST_LOG"
EOF
    chmod +x "$work/bin/$name"
done

QUALITY_BIN_DIR="$work/bin" \
QUALITY_TEST_LOG="$work/invocations" \
QUALITY_TIMEOUT_SECONDS=2 \
bash "$ROOT/scripts/check-quality-tools.sh" >"$work/output"

expected="$work/expected"
cat >"$expected" <<'EOF'
quality	cert-check
quality-alloc	alloc-check --suite hotpath
quality-data	test-plan --missing
quality-invariants	forbidden-scan --crate vb_compile
quality-labs	diff-test --suite strict-simulated
quality-perf	perf-report --emit yaml
EOF

diff -u "$expected" "$work/invocations"
grep -Fq 'check-quality-tools: all quality tools passed' "$work/output"
printf 'check-quality-tools self-test: passed\n'
