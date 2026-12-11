#!/usr/bin/env bash
set -euo pipefail

if [ -n "${TLA2TOOLS_JAR:-}" ]; then
  if [ ! -f "$TLA2TOOLS_JAR" ]; then
    echo "Error: TLA2TOOLS_JAR is set to '$TLA2TOOLS_JAR', but that file does not exist." >&2
    exit 1
  fi
  if ! command -v java >/dev/null 2>&1; then
    echo "Error: 'java' is required to run TLA2TOOLS_JAR ('$TLA2TOOLS_JAR'), but was not found on PATH." >&2
    exit 1
  fi
  run_tlc() {
    java -cp "$TLA2TOOLS_JAR" tlc2.TLC "$@"
  }
elif command -v tlc >/dev/null 2>&1; then
  run_tlc() {
    tlc "$@"
  }
else
  echo "Error: TLC model checker not found. Set TLA2TOOLS_JAR=/path/to/tla2tools.jar or install 'tlc' on PATH." >&2
  exit 1
fi

TLA=verification/tla
shopt -s nullglob
for cfg in "$TLA"/*.cfg; do
  tla="${cfg%.cfg}.tla"
  if [ -f "$tla" ]; then
    echo "Checking $tla..."
    run_tlc -seed 0 -config "$cfg" "$tla" 2>&1 | tail -3
  fi
done
