#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

violations=0

scan_paths=(
  scripts
  .moon
  .github
)

self_basename="$(basename "$0")"

scan_files() {
  local path="$1"
  if [ -d "$path" ]; then
    rg -n --no-heading --color=never --glob '!'"$self_basename" 'RUSTC_BOOTSTRAP' "$path" || true
  fi
}

echo "[check-no-rustc-bootstrap] scanning for RUSTC_BOOTSTRAP references..."
for p in "${scan_paths[@]}"; do
  out="$(scan_files "$p")"
  if [ -n "$out" ]; then
    echo "$out"
    violations=$((violations + $(printf '%s\n' "$out" | wc -l)))
  fi
done

if [ "$violations" -gt 0 ]; then
  echo ""
  echo "[check-no-rustc-bootstrap] FAIL: $violations RUSTC_BOOTSTRAP reference(s) found."
  echo "Per docs/rust-governance.md, RUSTC_BOOTSTRAP is forbidden."
  echo "Use pinned nightly toolchain (rust-toolchain.toml) instead."
  exit 1
fi

echo "[check-no-rustc-bootstrap] OK: no RUSTC_BOOTSTRAP references found."