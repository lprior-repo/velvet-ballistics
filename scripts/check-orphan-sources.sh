#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
mkdir -p target/gate-tools
rustup run nightly-2026-04-28 rustc --edition=2024 -O -Adead_code scripts/check_orphan_sources.rs \
  -o target/gate-tools/check-orphan-sources
exec target/gate-tools/check-orphan-sources
