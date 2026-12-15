#!/usr/bin/env bash
# Compile the collector against the workspace's already-built serde_json.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
for key in $(compgen -e); do
    case "$key" in
        CARGO_PROFILE_*|CARGO_TARGET_*|CARGO_ENCODED_*|RUSTC_*|RAYON_*|RUSTC|RUSTUP_TOOLCHAIN|CRITERION_HOME|VB_BENCH_LATENCY_BUDGET_US|LD_PRELOAD) unset "$key" ;;
    esac
done
export LC_ALL=C RUSTFLAGS=-Dwarnings CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
deps=target/debug/deps
for lib in "$deps"/libserde_json-*.rlib; do
    [[ -f "$lib" ]] || continue
    if rustup run nightly-2026-04-28 rustc --edition=2024 -Dwarnings \
        -L dependency="$deps" --extern serde_json="$lib" \
        evidence/benchmark-tools/capture.rs -o "$tmp/capture"; then
        "$tmp/capture" "$@"
        exit 0
    fi
done
echo 'Build workspace serde_json first (see evidence/benchmark-tools/README.md)' >&2
exit 1
