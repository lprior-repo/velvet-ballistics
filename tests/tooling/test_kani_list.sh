#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
SCRIPT="$ROOT/scripts/kani-list.sh"
PASSED=0; FAILED=0
HELPER_BIN=""
SCRATCH_ROOT="$ROOT/target/native-tools/tests/kani-list"
mkdir -p -- "$SCRATCH_ROOT"
export TMPDIR="$SCRATCH_ROOT" TMP="$SCRATCH_ROOT" TEMP="$SCRATCH_ROOT"

load_helper() {
  source "$ROOT/scripts/kani-json-helper.sh"
  HELPER_BIN="$(kani_json_helper_build)"
}

run_test() {
  local n="$1" f="$2"
  printf '  %-65s ' "$n"
  set +e; local out; out="$("$f" 2>&1)"; local rc=$?; set -e
  if [ "$rc" -eq 0 ]; then printf 'PASS\n'; PASSED=$((PASSED+1))
  else printf 'FAIL\n'; [ -n "$out" ] && printf '%s\n' "$out" | sed 's/^/    /'; FAILED=$((FAILED+1)); fi
}

test_i01() {
  local out; out="$("$SCRIPT" 2>&1)"; local rc=$?
  [ "$rc" -eq 2 ] || { printf 'expected exit 2 got %d\n' "$rc"; return 1; }
  echo "$out" | grep -qi 'usage' || { printf 'missing usage\n'; return 1; }
}

test_i02() {
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local fake_cargo; fake_cargo="$tmp/cargo"
  cat > "$fake_cargo" <<'FAKE_CARGO'
#!/usr/bin/env bash
echo "fake cargo: $*" >&2
exit 1
FAKE_CARGO
  chmod +x "$fake_cargo"

  local out; out="$(PATH="$tmp:/usr/bin:/bin" "$SCRIPT" vb_core 2>&1)"; local rc=$?
  [ "$rc" -eq 1 ] || { printf 'expected exit 1 got %d\n' "$rc"; return 1; }
  echo "$out" | grep -qi 'cargo kani is required' || { printf 'missing required cargo kani message\n'; return 1; }
}

test_i03() {
  if ! command -v cargo >/dev/null 2>&1; then printf 'SKIP: no cargo\n'; return 0; fi
  if ! "$ROOT/scripts/kani-checked.sh" --version >/dev/null 2>&1; then printf 'SKIP: no cargo kani\n'; return 0; fi
  load_helper
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local out; out="$(KANI_LIST_DIR="$tmp" "$SCRIPT" vb_core 2>&1)"; local rc=$?
  [ "$rc" -eq 0 ] || { printf 'exit %d: %s\n' "$rc" "$(echo "$out" | head -3)"; return 1; }
  echo "$out" | grep -q 'KANI_LIST_OK' || { printf 'missing KANI_LIST_OK\n'; return 1; }
  [ -f "$tmp/vb_core.json" ] || { printf 'missing evidence file\n'; return 1; }
  "$HELPER_BIN" validate-json "$tmp/vb_core.json" || { printf 'invalid JSON\n'; return 1; }
  local cnt; cnt="$("$HELPER_BIN" standard-harnesses "$tmp/vb_core.json")"
  [ -n "$cnt" ] && [ "$cnt" -gt 0 ] || { printf 'zero harnesses\n'; return 1; }
  printf '  vb_core: %s harnesses\n' "$cnt"
}

test_i04() {
  if ! command -v cargo >/dev/null 2>&1; then printf 'SKIP: no cargo\n'; return 0; fi
  if ! "$ROOT/scripts/kani-checked.sh" --version >/dev/null 2>&1; then printf 'SKIP: no cargo kani\n'; return 0; fi
  load_helper
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local out; out="$(KANI_LIST_DIR="$tmp" "$SCRIPT" vb_runtime 2>&1)"; local rc=$?
  [ "$rc" -eq 0 ] || { printf 'exit %d: %s\n' "$rc" "$(echo "$out" | head -3)"; return 1; }
  echo "$out" | grep -q 'KANI_LIST_OK' || { printf 'missing KANI_LIST_OK\n'; return 1; }
  [ -f "$tmp/vb_runtime.json" ] || { printf 'missing evidence file\n'; return 1; }
  "$HELPER_BIN" validate-json "$tmp/vb_runtime.json" || { printf 'invalid JSON\n'; return 1; }
  local cnt; cnt="$("$HELPER_BIN" standard-harnesses "$tmp/vb_runtime.json")"
  [ -n "$cnt" ] && [ "$cnt" -gt 0 ] || { printf 'zero harnesses\n'; return 1; }
  printf '  vb_runtime: %s harnesses\n' "$cnt"
}

test_i05() {
  if ! command -v cargo >/dev/null 2>&1; then printf 'SKIP: no cargo\n'; return 0; fi
  if ! "$ROOT/scripts/kani-checked.sh" --version >/dev/null 2>&1; then printf 'SKIP: no cargo kani\n'; return 0; fi
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local out; out="$(KANI_LIST_DIR="$tmp" "$SCRIPT" nonexistent_package_xyz_12345 2>&1)"; local rc=$?
  [ "$rc" -eq 1 ] || { printf 'expected exit 1 got %d\n' "$rc"; return 1; }
  [ ! -f "$tmp/nonexistent_package_xyz_12345.json" ] || { printf 'evidence file exists for bad package\n'; return 1; }
}

test_i06() {
  if ! command -v cargo >/dev/null 2>&1; then printf 'SKIP: no cargo\n'; return 0; fi
  if ! "$ROOT/scripts/kani-checked.sh" --version >/dev/null 2>&1; then printf 'SKIP: no cargo kani\n'; return 0; fi
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local out; out="$(KANI_LIST_DIR="$tmp" KANI_FEATURES='vb_runtime/kani-diagnostic-codes' "$SCRIPT" vb_runtime 2>&1)"; local rc=$?
  [ "$rc" -eq 1 ] || { printf 'expected exit 1 (fail-closed) got %d\n' "$rc"; return 1; }
  [ ! -f "$tmp/vb_runtime.json" ] || { printf 'evidence file should not exist\n'; return 1; }
}

test_i07() {
  if ! command -v cargo >/dev/null 2>&1; then printf 'SKIP: no cargo\n'; return 0; fi
  if ! "$ROOT/scripts/kani-checked.sh" --version >/dev/null 2>&1; then printf 'SKIP: no cargo kani\n'; return 0; fi
  grep -q 'kani-diagnostic-codes' "$ROOT/crates/vb_core/Cargo.toml" 2>/dev/null || { printf 'SKIP: vb_core has no kani-diagnostic-codes\n'; return 0; }
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local out; out="$(KANI_LIST_DIR="$tmp" KANI_FEATURES='vb_core/kani-diagnostic-codes' "$SCRIPT" vb_core 2>&1)"; local rc=$?
  [ "$rc" -eq 0 ] || { printf 'expected exit 0 got %d\n' "$rc"; return 1; }
  echo "$out" | grep -q 'KANI_LIST_OK' || { printf 'missing KANI_LIST_OK\n'; return 1; }
  [ -f "$tmp/vb_core.json" ] || { printf 'missing evidence file\n'; return 1; }
}

test_i08() {
  if ! command -v cargo >/dev/null 2>&1; then printf 'SKIP: no cargo\n'; return 0; fi
  if ! "$ROOT/scripts/kani-checked.sh" --version >/dev/null 2>&1; then printf 'SKIP: no cargo kani\n'; return 0; fi
  load_helper
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"; trap 'rm -rf "$tmp"' RETURN
  local out; out="$(KANI_LIST_DIR="$tmp" "$SCRIPT" vb_core 2>&1)"; local rc=$?
  [ "$rc" -eq 0 ] || { printf 'expected exit 0 got %d\n' "$rc"; return 1; }
  [ -f "$tmp/vb_core.json" ] || { printf 'evidence not in KANI_LIST_DIR\n'; return 1; }
  "$HELPER_BIN" validate-json "$tmp/vb_core.json" || { printf 'invalid JSON in override dir\n'; return 1; }
}

test_i09() {
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"
  cat > "$tmp/cargo" <<'FAKE'
#!/usr/bin/env bash
echo 'Kani Rust Verifier 0.69.01 (cargo plugin)'
FAKE
  chmod +x "$tmp/cargo"
  local rc=0
  PATH="$tmp:$PATH" "$ROOT/scripts/kani-checked.sh" --version || rc=$?
  rm -rf "$tmp"
  [ "$rc" -eq 1 ]
}

test_i10() {
  local tmp; tmp="$(mktemp -d "$SCRATCH_ROOT/case.XXXXXXXX")"
  cat > "$tmp/cargo" <<'FAKE'
#!/usr/bin/env bash
if [[ $* == 'kani --version' ]]; then
  echo 'Kani Rust Verifier 0.69.0 (cargo plugin)'
else
  echo "$*" >> "$TRACE"
  echo 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.'
fi
FAKE
  chmod +x "$tmp/cargo"
  TRACE="$tmp/log" PATH="$tmp:$PATH" "$ROOT/scripts/kani-checked.sh" --lib --harness one --harness two || return 1
  diff -u <(printf '%s\n' 'kani --lib --harness one' 'kani --lib --harness two') "$tmp/log" || return 1
  rm -rf "$tmp"
}

test_i11() (
  local tmp
  tmp="$(mktemp -d "$SCRATCH_ROOT/gate.XXXXXXXX")"
  cd "$tmp" || return 1
  mkdir scripts
  cp "$ROOT/scripts/kani-checked.sh" scripts/
  cat > cargo <<'FAKE'
#!/usr/bin/env bash
if [[ $* == 'kani --version' ]]; then
  echo 'Kani Rust Verifier 0.69.0 (cargo plugin)'
elif [[ $* == *'--harness missing'* ]]; then
  echo 'Complete - 0 successfully verified harnesses, 0 failures, 0 total.'
else
  echo "$*" >> trace
  echo 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.'
fi
FAKE
  chmod +x cargo
  export PATH="$tmp:$PATH"
  printf 'crate\tharness\tseconds\tstubbing\tsolver\nvb_core\tproof::quick\t59.99\tno\tdefault\nvb_storage\tproof::slow\t60\tyes\tz3\n' > kani-gate.tsv
  python3 "$ROOT/scripts/kani-gate.py" fast || return 1
  python3 "$ROOT/scripts/kani-gate.py" nightly || return 1
  diff -u <(printf '%s\n' 'kani --lib -p vb_core --all-features --exact --harness proof::quick' 'kani --lib -p vb_storage --all-features --exact --solver z3 -Z stubbing --harness proof::slow') trace || return 1
  printf 'vb_core\tmissing\t12\tno\tdefault\n' >> kani-gate.tsv
  if python3 "$ROOT/scripts/kani-gate.py" fast; then return 1; fi
  printf 'vb_core\tproof::quick\t59.99\tno\tdefault\n' >> kani-gate.tsv
  if python3 "$ROOT/scripts/kani-gate.py" nightly; then return 1; fi
  cd "$ROOT" || return 1
  rm -rf "$tmp"
)

main() {
  run_test "I01: exits 2 with usage when no args" test_i01
  run_test "I02: exits 1 when cargo kani missing" test_i02
  run_test "I03: valid JSON for vb_core with non-zero harnesses" test_i03
  run_test "I04: valid JSON for vb_runtime with non-zero harnesses" test_i04
  run_test "I05: exits 1 for nonexistent package" test_i05
  run_test "I06: fails closed on undeclared KANI_FEATURES" test_i06
  run_test "I07: succeeds with declared KANI_FEATURES" test_i07
  run_test "I08: outputs to KANI_LIST_DIR override" test_i08
  run_test "I09: rejects version prefix lookalikes" test_i09
  run_test "I10: isolates proof invocations" test_i10
  run_test "I11: exact gates enforce cutoff, stubs, missing and duplicate proofs" test_i11
  printf '\nKani-list results: %d passed, %d failed\n' "$PASSED" "$FAILED"
  [ "$FAILED" -eq 0 ]
}
main "$@"
