#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/verification/tla/AskQueueAuthority.{tla,cfg} "$work/"
cd "$work"
java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 -config AskQueueAuthority.cfg AskQueueAuthority > tlc.log || { cat tlc.log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' tlc.log
grep -E '^([0-9]+ states generated|The depth of the complete state graph)' tlc.log
awk '/^<< *"AUTH",/ {s=$0; active=1; nextrow=NR} active && NR!=nextrow {s=s " " $0} active && />>$/ {sub(/^<< *"AUTH", */, "", s); sub(/ *>>$/, "", s); gsub(/"/, "", s); gsub(/, */, "\t", s); print s; active=0} END {if(active) exit 1}' tlc.log | LC_ALL=C sort -u > rows
awk -F '\t' 'NF!=16 || seen[$1,$2,$3]++ {exit 1} END {if(NR!=32) exit 1}' rows
fixture="$root/crates/velvet_ballistics/tests/fixtures/ipc_authority.tsv"
case ${1:-} in
    --update-fixture) cp rows "$fixture" ;;
    '') diff -u "$fixture" rows ;;
    *) exit 2 ;;
esac
