#!/usr/bin/env bash
# TLC 1.8.0. Keep each mutation and its state store separate.
set -euo pipefail

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
specs="$root/specs"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$specs"/TimerAuthority.{tla,cfg} "$work/"

awk 'NF {$1=$1; print}' "$work/TimerAuthority.cfg" > "$work/normalized.cfg"
diff -u - "$work/normalized.cfg" <<'CFG'
SPECIFICATION Spec
INVARIANT
TypeOK
GenerationAdvances
PROPERTY
EnqueueAuthority
DispatchAuthority
ResolutionHistory
AutoPriority
CFG

check_model() {
    local name=$1 status=0
    local dir="$work/$name"
    local -a dump=()
    mkdir "$dir"
    cp "$work/TimerAuthority.cfg" "$dir/"
    if [[ "$name" == baseline ]]; then
        dump=(-dump dot graph.dot)
        cp "$work/TimerAuthority.tla" "$dir/"
    else
        local before=$2 after=$3 expected=$4 diagnostic=$5
        # Replace exactly one complete line, preserving TLA+ backslashes.
        BEFORE="$before" AFTER="$after" awk '
            $0 == ENVIRON["BEFORE"] { print ENVIRON["AFTER"]; hits++; next }
            { print }
            END { if (hits != 1) exit 1 }
        ' "$work/TimerAuthority.tla" > "$dir/TimerAuthority.tla" || {
            echo "Expected one mutation site for $name" >&2
            exit 1
        }
    fi
    (
        cd "$dir" || exit 1
        java -XX:+UseParallelGC -Xmx512m -cp "$jar" tlc2.TLC \
            -workers 1 -seed 0 -fp 0 "${dump[@]}" -config TimerAuthority.cfg TimerAuthority
    ) > "$dir/tlc.log" 2>&1 || status=$?
    if [[ "$name" == baseline ]]; then
        if [[ $status == 0 ]] &&
            grep -Fxq 'Model checking completed. No error has been found.' "$dir/tlc.log" &&
            grep -Fx '54 states generated, 22 distinct states found, 0 states left on queue.' "$dir/tlc.log"; then
            return
        fi
    elif [[ "$status" == "$expected" ]] && grep -Fxq "Error: $diagnostic is violated." "$dir/tlc.log"; then
        echo "$name caught by $diagnostic"
        return
    fi
    cat "$dir/tlc.log" >&2
    echo "Unexpected TLC outcome for TimerAuthority ($name), exit $status" >&2
    exit 1
}

check_model baseline
graph="$work/baseline/graph.dot"
rustc --edition=2024 -Dwarnings "$root/scripts/timer-oracle.rs" -o "$work/oracle"
"$work/oracle" "$graph" > "$work/traces.txt"
diff -u "$root/crates/vb_runtime/tests/fixtures/timer_authority.txt" "$work/traces.txt"
rustc --edition=2024 -Dwarnings --test "$root/scripts/timer-oracle.rs" -o "$work/oracle-tests"
TIMER_DOT="$graph" "$work/oracle-tests"
check_model reset-generation \
    "    /\\ generation' = IF generation = 1 THEN 2 ELSE 0" \
    "    /\\ generation' = IF generation = 1 THEN 1 ELSE 0" \
    12 'Invariant GenerationAdvances'
check_model stale-enqueue \
    "    /\\ accepted' = (token = generation)" \
    "    /\\ accepted' = (generation # 0)" \
    13 'Action property EnqueueAuthority'
check_model stale-dispatch \
    "    /\\ accepted' = (Head(inbox) = generation)" \
    "    /\\ accepted' = (generation # 0)" \
    13 'Action property DispatchAuthority'
check_model auto-overtakes-command \
    "    /\\ Len(inbox) = 0" \
    "    /\\ TRUE" \
    13 'Action property AutoPriority'
