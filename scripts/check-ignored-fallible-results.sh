#!/usr/bin/env bash
set -euo pipefail

ROOT="$(pwd -P)"
if [[ ! -f "$ROOT/Cargo.toml" || ! -d "$ROOT/crates" ]]; then
  echo "InvalidInvocation: run from repository root" >&2
  exit 64
fi

exec rustup run nightly-2026-04-28 cargo run --quiet --locked \
  --manifest-path scripts/fallible-gate/Cargo.toml \
  --target-dir "${CARGO_TARGET_DIR:-$ROOT/target/gate-tools}"
