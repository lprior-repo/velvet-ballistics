#!/usr/bin/env bash
# The DST model gate runs TLC only. Pass the CLI test binary to require Rust replay too.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo "Usage: $0 --model-only | CLI_TEST_BINARY" >&2
    exit 2
fi
binary=
if [[ $1 != --model-only ]]; then
    binary=$(realpath -e -- "$1")
    [[ -f $binary && -x $binary ]] || exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/launch.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export TMPDIR="$work" JAVA_TOOL_OPTIONS="-Djava.io.tmpdir=$work -Xmx256m -XX:+UseParallelGC"
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
model=$root/specs/tla/IpcLaunch
cp "$model".{tla,cfg} "$work/"
cd "$work"
check() { "${runner[@]}" -workers 1 -noGenerateSpecTE -seed 0 -fp 0 IpcLaunch; }
check >good 2>&1 || { tail -40 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -Fx '24 states generated, 20 distinct states found, 0 states left on queue.' good
sed -n '/^<</{s/[<>,]//g;p;}' good | LC_ALL=C sort -k1,1n -k2,2n > actual
diff -u "$model.rows" actual
if [[ -n $binary ]]; then
    selector=ipc_serve::launch::tests::launch_replays_tlc
    "$binary" --exact "$selector" | tee replay
    grep -Fx "test $selector ... ok" replay
fi
mutant() {
    sed "$1" "$model.tla" > IpcLaunch.tla
    if check >bad 2>&1; then echo "survived: $1"; exit 1; fi
    grep -F "Invariant $2 is violated" bad || { tail -30 bad; exit 1; }
}
mutant 's/fault = 2 THEN Fail(1)/fault = 2 THEN Fail(0)/' Drain
mutant 's/fault = 3 THEN Fail(1)/fault = 3 THEN Fail(0)/' Drain
mutant 's|waiting = 0 .* first = 1 THEN|waiting = 0 THEN|' Capacity
