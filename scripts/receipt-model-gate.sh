# Shared by the two recovery model checks. The runtime suite stages all
# regenerated fixtures together, after all controls have passed.
check_recovery_model() (
    set -euo pipefail
    local model=$1 fixture=$2 generated=$3 distinct=$4 staging="" status
    shift 4
    if [[ $# -ne 0 ]]; then
        [[ $# -eq 2 && $1 == --stage-fixture && -n $2 ]] || exit 2
        staging=$(realpath -m "$2")
    fi
    : "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
    local jar root work
    jar=$(realpath "$TLA2TOOLS_JAR")
    [[ -f $jar && -r $jar ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
    root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
    mkdir -p "$root/target"
    work=$(mktemp -d "$root/target/$model.XXXXXXXX")
    trap 'rm -rf -- "$work"' EXIT
    cd "$work"
    cp "$root/specs/tla/$model".{cfg,tla} .
    run() {
        java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 \
            -config "$1.cfg" "$model" >"$1.log" 2>&1
    }
    run "$model" || { tail -50 "$model.log" >&2; exit 1; }
    grep -Fx 'Model checking completed. No error has been found.' "$model.log"
    grep -Fx "$generated states generated, $distinct distinct states found, 0 states left on queue." "$model.log"
    awk -f "$root/scripts/tlc-replay-rows.awk" "$model.log" | LC_ALL=C sort -u >rows
    while read -r flag invariant; do
        sed "s/$flag = FALSE/$flag = TRUE/" "$model.cfg" >"$flag.cfg"
        status=0
        run "$flag" || status=$?
        if [[ $status != 12 ]] || ! grep -q "^Error: Invariant $invariant is violated" "$flag.log"; then
            tail -50 "$flag.log" >&2; exit 1
        fi
        echo "$model rejected $flag: $invariant"
    done
    if [[ -n $staging ]]; then
        mkdir -p "$staging/$(dirname "$fixture")"
        mv rows "$staging/$fixture"
    else
        diff -u "$root/crates/$fixture" rows
    fi
)
