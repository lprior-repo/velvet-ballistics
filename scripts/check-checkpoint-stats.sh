#!/usr/bin/env bash
# Check the fixture, replay actual server methods, and kill specific mutants.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
fixture=velvet_ballistics/tests/fixtures/checkpoint/stats.tsv
src=velvet_ballistics/src/ipc_serve
stage=
if (( $# )); then
    [[ $# == 2 && $1 == --stage-fixture && -d $2 ]] || exit 2
    stage=$(realpath "$2")
fi
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/checkpoint-stats.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export TMPDIR=$work
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -Xmx384m -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
cp "$root"/specs/tla/CheckpointStats.{tla,cfg} "$work/"
cd "$work"
check() {
    "${runner[@]}" -workers 1 -seed 0 -fp 0 -noGenerateSpecTE CheckpointStats
}
check >good 2>&1 || { tail -30 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -Fx '843 states generated, 468 distinct states found, 0 states left on queue.' good
sed -n '/^<</{s/[<>]//g;s/, */\t/g;p;}' good | LC_ALL=C sort >rows
awk -F '\t' 'NF != 14 || seen[$1,$2]++ {exit 1} END {if (NR != 465) exit 1}' rows
if [[ -z $stage ]]; then diff -u "$root/crates/$fixture" rows; fi
mutate() {
    python3 - "$@" <<'PY'
from pathlib import Path
import sys
source, output, before, after = sys.argv[1:]
text = Path(source).read_text()
if text.count(before) != 1:
    sys.exit('mutation site absent or ambiguous: ' + before)
Path(output).write_text(text.replace(before, after))
PY
}
model_fault() {
    mutate "$root/specs/tla/CheckpointStats.tla" CheckpointStats.tla "$2" "$3"
    if check >bad 2>&1; then echo "survived: $2"; exit 1; fi
    grep -F "Invariant $1 is violated" bad || { tail -30 bad; exit 1; }
}
model_fault Aggregated 'Clip(pending[i]+Delta[a][i])' 'pending[i]+Delta[a][i]'
model_fault Aggregated '<<1,1,0,1,2,0>>' '<<1,1,0,1,1,0>>'
model_fault Drained "emitted' = pending" "emitted' = Zero"
mkdir -p "$src" "$(dirname "$fixture")"
cp rows "$fixture"
cp "$root/crates/$src"/checkpoint_stats{,_replay}.rs "$src/"
compile() {
    printf 'mod ipc_serve { #[path="%s/checkpoint_stats.rs"] mod checkpoint_stats; }\n' "$work/$src" |
        rustc --test --edition 2024 - -o replay
}
compile
./replay
rust_fault() {
    mutate "$root/crates/$src/checkpoint_stats.rs" "$src/checkpoint_stats.rs" "$2" "$3"
    compile
    if ./replay --exact ipc_serve::checkpoint_stats::checkpoint_stats_replay::all_checkpoint_stats_prefixes >bad 2>&1; then
        echo "survived: $1"; exit 1
    fi
    grep -Eq 'pending seed=|emitted seed=|duplicate drain' bad || { tail -20 bad; exit 1; }
    echo "Rejected: $1"
}
rust_fault overflow 'count.saturating_add(1)' 'count.wrapping_add(1)'
rust_fault shadow 'self.matches.saturating_add(1)' 'self.matches.saturating_add(0)'
rust_fault drain 'let batch = std::mem::take(self);' 'let batch = std::mem::take(self); self.attempts = 1;'
rust_fault disclosure 'for reason in rejected {' 'if let Some(seq) = selected { self.rejected.insert(seq.to_string(), 1); } for reason in rejected {'
if [[ -n $stage ]]; then
    mkdir -p "$stage/$(dirname "$fixture")"
    cp rows "$stage/$fixture"
fi
