#!/usr/bin/env bash
set -euo pipefail

if ROOT="$(git rev-parse --show-toplevel 2>/dev/null)"; then
  :
elif ROOT="$(jj workspace root 2>/dev/null)"; then
  :
else
  ROOT="$PWD"
fi
cd "$ROOT"

mkdir -p target/gate-tools target/tmp
rustc --edition=2024 -Dwarnings -Adead_code -Aunused_imports scripts/check-test-integrity.rs -o target/gate-tools/check-test-integrity
if ! TMPDIR="$ROOT/target/tmp" target/gate-tools/check-test-integrity --self-test \
  >target/gate-tools/check-test-integrity-self-test.log 2>&1; then
  grep 'SelfTest.*FAIL\|^SelfTest:[a-z0-9-]*: [^PeF]' target/gate-tools/check-test-integrity-self-test.log >&2 || true
  echo 'test integrity: the self-test failed' >&2
  exit 3
fi
[[ "${1:-}" == --self-test ]] && { echo 'test integrity: self-test passed'; exit 0; }
target/gate-tools/check-test-integrity "$@"
