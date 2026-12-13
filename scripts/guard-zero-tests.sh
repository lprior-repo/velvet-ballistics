#!/usr/bin/env bash
set -euo pipefail

usage() {
  printf 'usage: bash scripts/guard-zero-tests.sh -- <cargo-test-args>\n' >&2
  printf '  wrapper for cargo test that rejects zero-test (vacuous) output\n' >&2
  printf '  exit 0: >0 applicable tests executed\n' >&2
  printf '  exit 1: 0 applicable tests or tooling failure\n' >&2
  printf '  exit 2: usage error\n' >&2
}

passthrough_marker_found=false
passthrough_args=()
for arg in "$@"; do
  if ! $passthrough_marker_found && [ "$arg" = "--" ]; then
    passthrough_marker_found=true
  elif $passthrough_marker_found; then
    passthrough_args+=("$arg")
  fi
done

if ! $passthrough_marker_found; then
  usage
  exit 2
fi

if [ "${#passthrough_args[@]}" -eq 0 ]; then
  printf 'guard-zero-tests: no cargo test arguments after --\n' >&2
  usage
  exit 2
fi

printf '[guard-zero-tests] running: %s\n' "${passthrough_args[*]}" >&2

output="$(mktemp)"
trap 'rm -f -- "$output"' EXIT
set +e
"${passthrough_args[@]}" >"$output" 2>&1
cargo_exit=$?
set -e

applicable_count=-1

count_line="$(grep -E '^running [0-9]+ tests?$' "$output" | head -1 || true)"
if [ -n "$count_line" ]; then
  applicable_count="$(printf '%s\n' "$count_line" | sed -nE 's/^running ([0-9]+) tests?$/\1/p')"
fi

if [ "$applicable_count" = "-1" ]; then
  result_line="$(grep -E '^test result:' "$output" | head -1 || true)"
  if [ -n "$result_line" ]; then
    passed="$(printf '%s\n' "$result_line" | sed -nE 's/.* ([0-9]+) passed.*/\1/p')"
    if [ -n "$passed" ]; then
      applicable_count="$passed"
    fi
  fi
fi

if [ "$applicable_count" = "-1" ]; then
  cargo_line="$(grep -E '^cargo test: [0-9]+ passed' "$output" | head -1 || true)"
  if [ -n "$cargo_line" ]; then
    applicable_count="$(printf '%s\n' "$cargo_line" | sed -nE 's/^cargo test: ([0-9]+) passed.*/\1/p')"
  fi
fi

if [ "$applicable_count" = "-1" ]; then
  cargo_filtered="$(grep -E '^cargo test: [0-9]+ passed, [0-9]+ filtered out' "$output" | head -1 || true)"
  if [ -n "$cargo_filtered" ]; then
    applicable_count="$(printf '%s\n' "$cargo_filtered" | sed -nE 's/^cargo test: ([0-9]+) passed.*/\1/p')"
  fi
fi

if [ "$cargo_exit" -ne 0 ]; then
  printf '[guard-zero-tests] cargo test exited %d — treating as tooling failure\n' "$cargo_exit" >&2
  if [ "$applicable_count" != "-1" ]; then
    printf '[guard-zero-tests] applicable test count: %d (cargo failed with exit %d)\n' "$applicable_count" "$cargo_exit" >&2
  fi
  cat "$output" >&2
  exit 1
fi

if [ "$applicable_count" = "-1" ]; then
  printf '[guard-zero-tests] FAIL: could not parse test count from cargo output.\n' >&2
  printf '[guard-zero-tests] Raw output:\n' >&2
  cat "$output" >&2
  exit 1
fi

if [ "$applicable_count" -le 0 ]; then
  printf '[guard-zero-tests] FAIL: zero applicable tests detected (count=%d). Refusing vacuous evidence.\n' "$applicable_count" >&2
  exit 1
fi

printf '[guard-zero-tests] PASS: %d applicable tests executed\n' "$applicable_count" >&2
exit 0
