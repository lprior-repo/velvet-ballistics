#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d "$PWD/target/query-window.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp specs/tla/QueryWindow.{cfg,tla} "$work/"
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
check() (
    cd "$work"
    "${runner[@]}" -workers 1 -noGenerateSpecTE -seed 0 -fp 0 QueryWindow
)
check >"$work/good" 2>&1 || { tail -40 "$work/good"; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' "$work/good"
grep -Fx '977 states generated, 378 distinct states found, 0 states left on queue.' "$work/good"
sed -n '/^<</{s/[<>,]//g;p;}' "$work/good" | LC_ALL=C sort -u >"$work/rows"
diff -u specs/tla/QueryWindow.rows "$work/rows"
for pair in 'TicketSafety:Upsert(table,Writes:Put(table,Writes' 'LossSafety:THEN lost+1:THEN lost' 'PageSafety:a[1] < b[1]:a[1] > b[1]' 'PageSafety:IF x[1] # 2 THEN waiting:IF x[1] # 2 THEN (IF s = 4 THEN <<>> ELSE waiting)'; do
    IFS=: read -r invariant before after <<<"$pair"
    python3 - "$before" "$after" "$work/QueryWindow.tla" <<'PY'
import pathlib, sys
before, after, dest = sys.argv[1:]
src = pathlib.Path('specs/tla/QueryWindow.tla').read_text()
if src.count(before) != 1:
    sys.exit('ambiguous mutation site')
pathlib.Path(dest).write_text(src.replace(before, after))
PY
    if check >"$work/bad" 2>&1; then echo "survived: $invariant"; exit 1; fi
    grep -F "Invariant $invariant is violated" "$work/bad" || { tail -40 "$work/bad"; exit 1; }
done
