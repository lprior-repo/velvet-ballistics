#!/usr/bin/env bash
# TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-crash-model.sh
# Tested with TLA+ tools v1.8.0. All mutants run in private directories.
set -euo pipefail

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
if [[ ! -f "$TLA2TOOLS_JAR" || ! -r "$TLA2TOOLS_JAR" ]]; then
    printf 'Cannot read %s\n' "$TLA2TOOLS_JAR" >&2
    exit 1
fi
jar=$(realpath "$TLA2TOOLS_JAR")
root=$(cd "$(dirname "$0")/.." && pwd)
specs="$root/specs"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# A smaller property set could still produce exactly the same state graph.
awk 'NF {$1=$1; print}' "$specs/QueueCrash.cfg" >"$work/normalized.cfg"
diff -u - "$work/normalized.cfg" <<'CFG'
SPECIFICATION Spec
INVARIANT
TypeOK
NoDuplicates
AtomicPrefix
AcknowledgedRowsCommitted
FinishedCorrectly
PROPERTY
PrefixMonotonic
EventuallyFinished
CFG

check_model() {
    local variant=$1 expected=$2 property=$3 status=0 verb=is
    if [[ $variant == no-restart-progress ]]; then
        verb=was
    fi
    local dir="$work/$variant"
    cp "$specs/QueueCrash.cfg" "$dir/"
    (
        cd "$dir" || exit 1
        java -XX:+UseParallelGC -Xmx512m -cp "$jar" tlc2.TLC \
            -workers 1 -seed 0 -fp 0 -dump dot graph.dot -config QueueCrash.cfg QueueCrash
    ) >"$dir/tlc.log" 2>&1 || status=$?
    if [[ $variant == baseline ]]; then
        # Pin the bounded graph. Removing crash after final acknowledgement
        # drops two generated states while leaving the distinct count intact.
        if [[ $status == 0 ]] &&
            grep -Fxq 'Model checking completed. No error has been found.' "$dir/tlc.log" &&
            grep -Fq 'Finished checking temporal properties' "$dir/tlc.log" &&
            grep -Fx '71 states generated, 47 distinct states found, 0 states left on queue.' "$dir/tlc.log"; then
            return
        fi
    elif [[ $status == "$expected" ]] && grep -Fxq "Error: $property $verb violated." "$dir/tlc.log"; then
        printf '%s caught by %s\n' "$variant" "$property"
        return
    fi
    cat "$dir/tlc.log" >&2
    printf 'Unexpected TLC outcome for QueueCrash (%s), exit %s\n' "$variant" "$status" >&2
    exit 1
}

mkdir "$work"/{baseline,split,duplicate,lost,skip-first-commit,no-restart-progress}
model="$work/baseline/QueueCrash.tla"
cp "$specs/QueueCrash.tla" "$model"
check_model baseline 0 ''
rustc --edition=2024 -Dwarnings "$root/scripts/queue-crash-oracle.rs" -o "$work/queue-crash-oracle"
"$work/queue-crash-oracle" "$work/baseline/graph.dot" >"$work/prefixes.txt"
diff -u "$root/crates/vb_storage/src/queue/writer/crash_prefixes.txt" "$work/prefixes.txt"
rustc --edition=2024 -Dwarnings --test "$root/scripts/queue-crash-oracle.rs" -o "$work/oracle-tests"
QUEUE_CRASH_DOT="$work/baseline/graph.dot" "$work/oracle-tests"

sed 's/LET batch == Groups\[cursor\]/LET batch == <<Head(Groups[cursor])>>/' \
    "$model" >"$work/split/QueueCrash.tla"
sed 's/SelectSeq(batch, LAMBDA row : .*$/batch/' "$model" >"$work/duplicate/QueueCrash.tla"
sed "s/UNCHANGED committed$/committed' = <<>>/" "$model" >"$work/lost/QueueCrash.tla"
sed 's/LET batch == Groups\[cursor\]/LET batch == IF cursor = 1 THEN <<>> ELSE Groups[cursor]/' \
    "$model" >"$work/skip-first-commit/QueueCrash.tla"
# Keep a Down stutter enabled to isolate the liveness violation.
sed '/^Progress ==/s|Restart$|(phase = "Down" /\\ UNCHANGED vars)|' \
    "$model" >"$work/no-restart-progress/QueueCrash.tla"
check_model split 12 'Invariant AtomicPrefix'
check_model duplicate 12 'Invariant NoDuplicates'
check_model lost 13 'Action property PrefixMonotonic'
check_model skip-first-commit 12 'Invariant AcknowledgedRowsCommitted'
check_model no-restart-progress 13 'Temporal property EventuallyFinished'
