#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f $jar && -r $jar ]] || { printf 'Unreadable jar: %s\n' "$jar" >&2; exit 1; }
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
fixture="$root/crates/workspace_tests/tests/fixtures/public_release_model.tsv"
update=false
case $# in
  0) ;;
  1) if [[ $1 == --update-fixture ]]; then update=true; else exit 2; fi;;
  *) exit 2;;
esac
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/verification/tla/PublicRelease.{tla,cfg} "$work/"
if ! (cd "$work" && java -XX:+UseParallelGC -Xmx512m -cp "$jar" tlc2.TLC \
    -workers 1 -seed 0 -fp 0 -config PublicRelease.cfg PublicRelease) > "$work/tlc.log" 2>&1; then
  cat "$work/tlc.log" >&2
  exit 1
fi
grep -E '^(Model checking completed|[0-9]+ states generated|The depth of the complete state graph)' "$work/tlc.log"
grep -Fxq 'Model checking completed. No error has been found.' "$work/tlc.log"
awk '/^<< *"public-release-v1",/ {tuple = $0; nextline = 1}
nextline && !/^<< *"public-release-v1",/ {tuple = tuple " " $0}
nextline && />>$/ {
  sub(/^<< */, "", tuple)
  sub(/ *>>$/, "", tuple)
  if (split(tuple, row, /, +/) != 12) exit 1
  for (i = 2; i <= 7; i++) {
    if (row[i] !~ /^"[a-z-]+"$/) exit 1
    gsub(/"/, "", row[i])
  }
  for (i = 8; i <= 12; i++) if (row[i] !~ /^[0-9]+$/) exit 1
  for (i = 2; i <= 12; i++) printf "%s%s", row[i], (i == 12 ? "\n" : "\t")
  nextline = 0
}
END {if (nextline) exit 1}' "$work/tlc.log" | sort -u > "$work/decisions.tsv"
if [[ $(wc -l < "$work/decisions.tsv") -ne 82 ]]; then
  printf 'Expected 82 terminal release decisions from TLC\n' >&2
  exit 1
fi
cut -f1-6 "$work/decisions.tsv" | awk 'seen[$0]++ {exit 1}'
if ! $update; then diff -u "$fixture" "$work/decisions.tsv"; fi
bash "$root/crates/workspace_tests/tests/tooling/github_source_archives.sh" --model-rows "$work/decisions.tsv"
if $update; then cp "$work/decisions.tsv" "$fixture"; fi
