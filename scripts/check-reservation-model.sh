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
python3 "$root/scripts/reservation-oracle.py" "$work/runtime/graph.dot" > "$work/rows.txt"
diff -u "$root/crates/vb_runtime/tests/fixtures/shard_reservations.txt" "$work/rows.txt"

# Redirect one valid Recover(1) edge to an impossible two-run recovery.
# Preserve every node and the number of distinct edges so only the recovery
# comparison can detect the missing transition, independently of TLC counts.
python3 - "$root/scripts/reservation-oracle.py" "$work/runtime/graph.dot" <<'PYTHON'
from pathlib import Path
import re
import runpy
import sys

oracle = runpy.run_path(sys.argv[1])
path = Path(sys.argv[2])
dot = path.read_text()
ids = {}
for match in re.finditer(r'^(-?\d+) \[label=("(?:[^"\\]|\\.)*"),', dot, re.MULTILINE):
    state, _ = oracle["parse_node"](match[2])
    ids[state] = match[1]

start = oracle["State"](("recoverable",) * 3, (3, 6, 6), False)
one = start._replace(phase=("active", "recoverable", "recoverable"))
two = start._replace(phase=("active", "active", "recoverable"))
before = f"\n{ids[start]} -> {ids[one]} ["
after = f"\n{ids[start]} -> {ids[two]} ["
if dot.count(before) != 1 or after in dot:
    raise SystemExit("Expected one distinct Recover(1) edge to redirect")
mutant = path.with_name("missing-recovery.dot")
mutant.write_text(dot.replace(before, after, 1))
try:
    oracle["project"](mutant)
except ValueError as error:
    if str(error) != f"recovery mismatch for run 1 in {start}":
        raise
    print("missing-recovery caught by recovery projection")
else:
    raise SystemExit("Oracle accepted a missing Recover(1) edge")
PYTHON

python3 - "$work" <<'PYTHON'
from pathlib import Path
import sys

root = Path(sys.argv[1])
model = (root / "baseline/ShardReservations.tla").read_text()
for name, before, after in [
    ("wrong-debit", "cost' = cost - Cost[r]", "cost' = cost - 1"),
    ("missing-release", r"owners' = owners \ {r}",
     r"""owners' = IF destination = "released" THEN owners ELSE owners \ {r}"""),
    ("lost-admission", 'THEN "recoverable" ELSE', 'THEN "new" ELSE'),
    ("missing-count", "count' = count + 1", "count' = count"),
    ("overcommit", r"/\ FitsRun(r)", r"/\ TRUE"),
    ("reset-on-restart", r"""steps' = 0
    /\ UNCHANGED <<capacity, durable>>""",
     r"""steps' = 0
    /\ capacity' = Wide
    /\ UNCHANGED durable"""),
    ("reset-on-refusal", r"/\ UNCHANGED ledger",
     r"""/\ capacity' = Wide /\ UNCHANGED <<phase, owners, durable, count, cost, steps>>"""),
]:
    if model.count(before) != 1:
        raise SystemExit(f"Expected exactly one mutation site for {name}")
    (root / name).mkdir()
    (root / name / "ShardReservations.tla").write_text(model.replace(before, after, 1))
PYTHON
check_model wrong-debit ExactUsage
check_model missing-release ExactOwnership
check_model lost-admission DurableAdmissions
check_model missing-count ExactCount
check_model overcommit WithinCapacity
check_model reset-on-refusal RefusalPreservesLedger
check_model reset-on-restart RestartPreservesCapacity
