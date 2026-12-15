#!/usr/bin/env bash
# TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-reservation-model.sh
set -euo pipefail

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
jar=$(realpath "$TLA2TOOLS_JAR")
[[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
specs="$root/specs"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

# Graph size alone cannot detect dropping an invariant from the configuration.
awk 'NF {$1=$1; print}' "$specs/ShardReservations.cfg" > "$work/normalized.cfg"
diff -u - "$work/normalized.cfg" <<'CFG'
SPECIFICATION Spec
INVARIANT
ExactOwnership
DurableAdmissions
ExactCount
ExactUsage
TypeOK
WithinCapacity
PROPERTY
RefusalPreservesLedger
RestartPreservesCapacity
CFG

check_model() {
    local name=$1 property=$2 status=0 expected=12 kind=Invariant
    if [[ $property == RefusalPreservesLedger || $property == RestartPreservesCapacity ]]; then
        expected=13
        kind='Action property'
    fi
    local dir="$work/$name"
    cp "$specs/ShardReservations.cfg" "$dir/"
    local counts='17843 states generated, 1717 distinct states found, 0 states left on queue.'
    local -a dump=()
    if [[ $name == runtime ]]; then
        printf '\nCONSTANT Steps <- RuntimeSteps\n' >> "$dir/ShardReservations.cfg"
        dump=(-dump dot graph.dot)
        counts='18675 states generated, 1829 distinct states found, 0 states left on queue.'
    fi
    (
        cd "$dir" || exit 1
        java -XX:+UseParallelGC -Xmx512m -cp "$jar" tlc2.TLC \
            -workers 1 -seed 0 -fp 0 "${dump[@]}" -config ShardReservations.cfg ShardReservations
    ) > "$dir/tlc.log" 2>&1 || status=$?
    if [[ $name == baseline || $name == runtime ]]; then
        if [[ $status == 0 ]] &&
            grep -Fxq 'Model checking completed. No error has been found.' "$dir/tlc.log" &&
            grep -Fx "$counts" "$dir/tlc.log"; then
            return
        fi
    elif [[ $status == "$expected" ]] && grep -Fxq "Error: $kind $property is violated." "$dir/tlc.log"; then
        printf '%s caught by %s\n' "$name" "$property"
        return
    fi
    cat "$dir/tlc.log" >&2
    echo "Unexpected TLC outcome for $name (exit $status)" >&2
    exit 1
}

mkdir "$work/baseline"
model="$work/baseline/ShardReservations.tla"
cp "$specs/ShardReservations.tla" "$model"
check_model baseline ''
mkdir "$work/runtime"
cp "$model" "$work/runtime/"
check_model runtime ''
rustc --edition=2024 -Dwarnings --test "$root/scripts/reservation-oracle.rs" -o "$work/oracle-tests"
"$work/oracle-tests"
rustc --edition=2024 -Dwarnings "$root/scripts/reservation-oracle.rs" -o "$work/reservation-oracle"
# Check the recovered ledger and redirect a single edge before creating mutants.
"$work/reservation-oracle" "$work/runtime/graph.dot" "$work" > "$work/rows.txt"
diff -u "$root/crates/vb_runtime/tests/fixtures/shard_reservations.txt" "$work/rows.txt"

check_model wrong-debit ExactUsage
check_model missing-release ExactOwnership
check_model lost-admission DurableAdmissions
check_model missing-count ExactCount
check_model overcommit WithinCapacity
check_model reset-on-refusal RefusalPreservesLedger
check_model reset-on-restart RestartPreservesCapacity
