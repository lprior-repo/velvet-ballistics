#!/usr/bin/env bash

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="$ROOT/crates/vb_core/src/proof_kernels/step_state.rs"

if [[ ! -f "$SRC" ]]; then
  echo "ERROR: $SRC not found" >&2
  exit 1
fi

VARIANTS=$(sed -n '/pub enum StepState/,/^}/p' "$SRC" | \
  grep -E '^[[:space:]]*[A-Z][a-zA-Z0-9]*' | \
  grep -v 'enum StepState' | \
  sed 's/^[[:space:]]*//' | \
  sed 's/,$//' | \
  sort -u)

VARIANT_COUNT=$(echo "$VARIANTS" | wc -l)
echo "Found $VARIANT_COUNT enum variants: $(echo "$VARIANTS" | tr '\n' ' ')"

TRANSITION_STATES=$(sed -n '/const VALID_TRANSITIONS/,/^\];/p' "$SRC" | \
  grep -oE 'StepState::[A-Za-z_]+' | \
  sed 's/StepState:://' | \
  sort -u)

TRANSITION_STATE_COUNT=$(echo "$TRANSITION_STATES" | wc -l)
echo "Found $TRANSITION_STATE_COUNT unique states in VALID_TRANSITIONS: $(echo "$TRANSITION_STATES" | tr '\n' ' ')"

MISSING=""
for variant in $VARIANTS; do
  if ! echo "$TRANSITION_STATES" | grep -qx "$variant"; then
    MISSING="$MISSING $variant"
  fi
done

if [[ -n "$MISSING" ]]; then
  echo "FAIL: Enum variants missing from VALID_TRANSITIONS:$MISSING" >&2
  exit 1
fi

PHANTOM=""
for state in $TRANSITION_STATES; do
  if ! echo "$VARIANTS" | grep -qx "$state"; then
    PHANTOM="$PHANTOM $state"
  fi
done

if [[ -n "$PHANTOM" ]]; then
  echo "FAIL: Phantom state references:$PHANTOM" >&2
  exit 1
fi

extract_fn_states() {
  local fn_name="$1"
  local start_line
  start_line="$(grep -n "^pub fn ${fn_name}" "$SRC" | head -1 | cut -d: -f1 || true)"
  if [[ -z "$start_line" ]]; then
    start_line="$(grep -n "^fn ${fn_name}" "$SRC" | head -1 | cut -d: -f1 || true)"
  fi
  if [[ -z "$start_line" ]]; then
    start_line="$(grep -n "fn ${fn_name}" "$SRC" | head -1 | cut -d: -f1 || true)"
  fi
  
  if [[ -z "$start_line" ]]; then
    return
  fi
  
  sed -n "${start_line},/^}/p" "$SRC" | \
    grep -oE 'StepState::[A-Za-z_]+' | \
    sed 's/StepState:://' | \
    sort -u
}

TERMINAL_FROM_MATCHES=$(extract_fn_states "is_terminal" | sort -u)
TERMINAL_FROM_FUNC=$(extract_fn_states "terminal_states" | sort -u)

if [[ "$TERMINAL_FROM_MATCHES" != "$TERMINAL_FROM_FUNC" ]]; then
  echo "FAIL: is_terminal() and terminal_states() inconsistent:" >&2
  echo "  is_terminal() matches:    $(echo "$TERMINAL_FROM_MATCHES" | tr '\n' ' ')" >&2
  echo "  terminal_states() lists:  $(echo "$TERMINAL_FROM_FUNC" | tr '\n' ' ')" >&2
  exit 1
fi

NON_TERMINAL_FROM_MATCHES=$(echo "$VARIANTS" | while read -r v; do
  if ! echo "$TERMINAL_FROM_MATCHES" | grep -qx "$v"; then
    echo "$v"
  fi
done | sort -u)

NON_TERMINAL_FROM_FUNC=$(extract_fn_states "non_terminal_states" | sort -u)

if [[ "$NON_TERMINAL_FROM_MATCHES" != "$NON_TERMINAL_FROM_FUNC" ]]; then
  echo "FAIL: non_terminal_states() inconsistent:" >&2
  echo "  Derived from enum:        $(echo "$NON_TERMINAL_FROM_MATCHES" | tr '\n' ' ')" >&2
  echo "  non_terminal_states() fn: $(echo "$NON_TERMINAL_FROM_FUNC" | tr '\n' ' ')" >&2
  exit 1
fi

if [[ "$VARIANT_COUNT" -ne "$TRANSITION_STATE_COUNT" ]]; then
  echo "FAIL: Variant count ($VARIANT_COUNT) != transition states ($TRANSITION_STATE_COUNT)" >&2
  exit 1
fi

echo "PASS: StepState enum ($VARIANT_COUNT variants) fully covered by VALID_TRANSITIONS matrix."
echo "PASS: is_terminal() and terminal_states() consistent."
echo "PASS: non_terminal_states() consistent."
exit 0
