#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$root/target"
work=$(mktemp -d "$root/target/reduce-each.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/ReduceEach.{tla,cfg,trace} "$work/"
cd "$work"
checker=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    checker=(java -XX:+UseParallelGC -Xmx384m -cp "$TLA2TOOLS_JAR" tlc2.TLC)
fi
run() {
    "${checker[@]}" -workers 1 -seed 0 -fp 0 -config "$1" ReduceEach > log 2>&1
}
run ReduceEach.cfg || { tail -50 log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' log
grep -Fx '64 states generated, 58 distinct states found, 0 states left on queue.' log
grep '^<<' log | LC_ALL=C sort > actual
diff -u ReduceEach.trace actual
mutant() {
    sed "s/^CONSTANT Bug = 0$/CONSTANT Bug = $1/" ReduceEach.cfg > mutant.cfg
    if run mutant.cfg; then echo "Mutant $1 survived" >&2; exit 1; fi
    grep -F "Invariant $2 is violated" log || { tail -50 log >&2; exit 1; }
}
mutant 1 Binding
mutant 2 Resume
mutant 3 Prefix
