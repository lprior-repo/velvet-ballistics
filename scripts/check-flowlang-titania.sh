#!/usr/bin/env bash
# Titania on the two Flowlang crates: the fast checks, then the compiler lints.
# `titania-check run-lane dylint` covers the whole workspace, so this calls the
# same installed library for these packages only.
set -euo pipefail
cd "$(dirname "$0")/.."

mapfile -t files < <(git ls-files 'crates/flowlang/src/*.rs' 'crates/flow_kernel/src/*.rs' | sort -u)
if [ "${#files[@]}" -eq 0 ]; then
  echo 'no Flowlang sources found' >&2
  exit 1
fi
status=0
titania-check tiger "${files[@]}" || status=1

pin="${TITANIA_DYLINT_NIGHTLY:-nightly-2026-08-21}"
host="$(rustup run "$pin" rustc -vV | sed -n 's/^host: //p')"
lib="$HOME/.local/bin/libtitania_dylint@${pin}-${host}.so"
if [ ! -f "$lib" ]; then
  echo "missing $lib: build titania-dylint for $pin" >&2
  exit 1
fi
RUSTUP_TOOLCHAIN="$pin" CARGO_TARGET_DIR="$PWD/target/flowlang-dylint" \
  cargo dylint --lib-path "$lib" -- --locked -p flow-kernel -p flowlang || status=1
exit "$status"
