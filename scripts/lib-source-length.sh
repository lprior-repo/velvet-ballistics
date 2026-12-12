#!/usr/bin/env bash

set -euo pipefail

if [[ "${BASH_VERSINFO[0]}" -ge 3 ]]; then
  shopt -s extglob 2>/dev/null || true
fi

sl_categories() {
  printf '%s\n' \
    generated \
    perf \
    kani \
    verus \
    flux \
    verification \
    test_in_src \
    test_top_level \
    production
}

sl_categorize() {
  local file="$1"

  case "$file" in
    */src/generated/*|*/src/generated.rs)  printf 'generated\n'; return 0 ;;
    */src/perf/*|*/src/perf.rs)            printf 'perf\n';      return 0 ;;
  esac

  case "$file" in
    verification/kani/*.rs|contracts/kani/*.rs)
      printf 'kani\n'; return 0 ;;
    verification/verus/*.rs|contracts/verus/*.rs)
      printf 'verus\n'; return 0 ;;
    verification/flux/*.rs|contracts/flux/*.rs)
      printf 'flux\n'; return 0 ;;
    */src/verification/kani/*.rs)
      printf 'kani\n'; return 0 ;;
    */src/verification/verus/*.rs)
      printf 'verus\n'; return 0 ;;
    */src/verification/flux/*.rs)
      printf 'flux\n'; return 0 ;;
    */src/verification.rs|*/src/verification/*.rs)
      printf 'verification\n'; return 0 ;;
    */src/kani_[a-zA-Z0-9_]*.rs)
      printf 'kani\n'; return 0 ;;
    */src/kani_*/*.rs)
      printf 'kani\n'; return 0 ;;
    */src/verus_[a-zA-Z0-9_]*.rs)
      printf 'verus\n'; return 0 ;;
    */src/verus_*/*.rs)
      printf 'verus\n'; return 0 ;;
  esac

  case "$file" in
    crates/[^/]*/src/tests.rs|crates/[^/]*/src/*_tests.rs|crates/[^/]*/src/tests_*.rs|crates/[^/]*/src/*tests*.rs)
      printf 'test_in_src\n'; return 0 ;;
    */src/tests.rs|*/src/*_tests.rs|*/src/tests_*.rs|*/src/*tests*.rs)
      printf 'test_in_src\n'; return 0 ;;
    crates/[^/]*/src/*/tests.rs|crates/[^/]*/src/*/*tests*.rs|crates/[^/]*/src/*/_tests.rs|crates/[^/]*/src/*/tests_*.rs|crates/[^/]*/src/*/tests/*.rs)
      printf 'test_in_src\n'; return 0 ;;
    */src/*/tests.rs|*/src/*/*tests*.rs|*/src/*/_tests.rs|*/src/*/tests_*.rs|*/src/*/tests/*.rs)
      printf 'test_in_src\n'; return 0 ;;
    crates/[^/]*/src/*/*/tests.rs|crates/[^/]*/src/*/*/*tests*.rs|crates/[^/]*/src/*/*/_tests.rs|crates/[^/]*/src/*/*/tests_*.rs|crates/[^/]*/src/*/*/tests/*.rs)
      printf 'test_in_src\n'; return 0 ;;
    */src/*/*/tests.rs|*/src/*/*/*tests*.rs|*/src/*/*/_tests.rs|*/src/*/*/tests_*.rs|*/src/*/*/tests/*.rs)
      printf 'test_in_src\n'; return 0 ;;
    crates/[^/]*/src/*/*/*/tests.rs|crates/[^/]*/src/*/*/*/*tests*.rs|crates/[^/]*/src/*/*/*/_tests.rs|crates/[^/]*/src/*/*/*/tests_*.rs|crates/[^/]*/src/*/*/*/tests/*.rs)
      printf 'test_in_src\n'; return 0 ;;
    */src/*/*/*/tests.rs|*/src/*/*/*/*tests*.rs|*/src/*/*/*/_tests.rs|*/src/*/*/*/tests_*.rs|*/src/*/*/*/tests/*.rs)
      printf 'test_in_src\n'; return 0 ;;
  esac

  case "$file" in
    crates/[^/]*/tests.rs|crates/[^/]*/tests/*.rs|crates/[^/]*/tests_*.rs|crates/[^/]*/benches/*.rs|benches/*.rs)
      printf 'test_top_level\n'; return 0 ;;
  esac

  case "$file" in
    crates/[^/]*/src/*.rs|crates/[^/]*/src/*/*.rs|crates/[^/]*/src/*/*/*.rs|crates/[^/]*/src/*/*/*/*.rs)
      printf 'production\n'; return 0 ;;
    */src/*.rs)
      printf 'production\n'; return 0 ;;
  esac

  printf 'production\n'
}

sl_limit() {
  local category="$1"
  case "$category" in
    production)         printf '300\n' ;;
    test_in_src)        printf '1500\n' ;;
    test_top_level)     printf '3000\n' ;;
    kani)               printf '800\n' ;;
    verus)              printf '800\n' ;;
    flux)               printf '800\n' ;;
    verification)       printf '600\n' ;;
    generated|perf)     printf -- '-1\n' ;;
    *)                  printf -- '-1\n' ;;
  esac
}

sl_warn_at() {
  local category="$1"
  case "$category" in
    production)         printf '240\n' ;;
    test_in_src)        printf '1200\n' ;;
    test_top_level)     printf '2400\n' ;;
    kani)               printf '640\n' ;;
    verus)              printf '640\n' ;;
    flux)               printf '640\n' ;;
    verification)       printf '480\n' ;;
    generated|perf|*)   printf -- '-1\n' ;;
  esac
}

sl_is_excluded() {
  local category="$1"
  local lim
  lim=$(sl_limit "$category")
  [[ "$lim" -lt 0 ]]
}

sl_is_test_like() {
  local file="$1"
  case "$file" in
    tests.rs|tests/*.rs|tests_*.rs|*_tests.rs|_tests/*.rs|benches/*.rs)
      return 0 ;;
    *)
      return 1 ;;
  esac
}

sl_bead_id_valid() {
  [[ "$1" =~ ^vb-[a-z0-9]+(\.[a-z0-9]+)*$ ]]
}
