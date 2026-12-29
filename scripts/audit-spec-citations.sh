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

mkdir -p target/gate-tools
rustup run nightly-2026-04-28 rustc --edition=2024 -Adead_code scripts/audit-spec-citations.rs \
  -o target/gate-tools/audit-spec-citations
exec target/gate-tools/audit-spec-citations "$ROOT" "$@"
