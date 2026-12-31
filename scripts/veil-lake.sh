#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
base="$root/target/veil-tools"
export ELAN_HOME="$base/elan" XDG_CACHE_HOME="$base/cache" TMPDIR="$base/tmp"
export LAKE_CACHE_DIR="$base/cache/lake" npm_config_cache="$base/cache/npm"
mkdir -p "$ELAN_HOME" "$XDG_CACHE_HOME" "$TMPDIR"
cd "$root/verification/veil"
# Lake dependencies invoke lean directly, even when elan has no global shims.
toolchain="$(<lean-toolchain)"
prefix="$(elan run --install "$toolchain" lean --print-prefix)"
export PATH="$prefix/bin:$PATH"
exec "$prefix/bin/lake" "$@"
