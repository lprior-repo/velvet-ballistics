#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
mkdir -p "$root/target"
work=$(mktemp -d "$root/target/server-exit.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
spec=$root/specs/tla/ServerExit.tla
cp "$spec" "$root/specs/tla/ServerExit.cfg" .
diff -u ServerExit.cfg - <<'CFG'
SPECIFICATION Spec
INVARIANTS OneAttempt Custody Precedence
PROPERTY Terminates
CFG
run() {
    java -XX:+UseParallelGC -Xmx256m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 ServerExit > tlc.log 2>&1
}
run || { tail -40 tlc.log; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' tlc.log
grep -Fx '20 states generated, 16 distinct states found, 0 states left on queue.' tlc.log
grep -F 'Finished checking temporal properties' tlc.log
awk -f "$root/scripts/tlc-replay-rows.awk" tlc.log | LC_ALL=C sort -u > rows
diff -u "$root/crates/velvet_ballistics/tests/fixtures/server_exit.txt" rows
mutate() {
    sed "$2" "$spec" > ServerExit.tla
    if run; then echo "survived: $1" >&2; exit 1; fi
    grep -F "Invariant $1 is violated" tlc.log || { tail -40 tlc.log; exit 1; }
}
mutate OneAttempt 's/attempts + 1/attempts + 0/'
mutate OneAttempt 's/attempts + 1/attempts + 2/'
mutate Custody 's/"Cancel" THEN 1 ELSE 0/"Cancel" THEN 0 ELSE 0/'
mutate Custody '/^Finish ==/,/UNCHANGED/s/Tail(queue)/<<>>/'
mutate Precedence 's/THEN "Duplicate"/THEN IF fault = 1 THEN "Missing" ELSE "Duplicate"/'
mutate Precedence 's/THEN "Missing" ELSE "Success"/THEN "Success" ELSE "Success"/'
