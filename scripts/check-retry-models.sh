#!/usr/bin/env bash
# Usage: TLA2TOOLS_JAR=/path/to/tla2tools.jar scripts/check-retry-models.sh
# Tested with TLA+ tools v1.8.0. TLC exit code 12 means a safety violation.
set -euo pipefail

: "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}"
if [[ ! -f "$TLA2TOOLS_JAR" || ! -r "$TLA2TOOLS_JAR" ]]; then
    printf 'Cannot read %s\n' "$TLA2TOOLS_JAR" >&2
    exit 1
fi
jar=$(realpath "$TLA2TOOLS_JAR")
specs=$(cd "$(dirname "$0")/../specs" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

check_model() {
    local model=$1 cfg=$2 variant=$3
    local dir="$work/$cfg-$variant" status=0
    mkdir "$dir"
    cp "$specs/$cfg.cfg" "$dir/"
    cp "$work/$variant/$model.tla" "$dir/"
    printf '%s.cfg (%s)\n' "$cfg" "$variant"
    (
        cd "$dir" || exit 1
        java -XX:+UseParallelGC -Xmx512m -cp "$jar" tlc2.TLC \
            -workers 1 -seed 0 -fp 0 -config "$cfg.cfg" "$model"
    ) >"$dir/tlc.log" 2>&1 || status=$?
    if [[ "$variant" == baseline ]]; then
        # Reject a vacuous check that never left the initial state.
        if [[ $status == 0 ]] &&
            grep -Fq 'Model checking completed. No error has been found.' "$dir/tlc.log" &&
            grep -E '^[0-9]+ states generated, ([2-9]|[1-9][0-9]+) distinct states found, 0 states left on queue\.$' "$dir/tlc.log"; then
            return
        fi
    elif [[ $status == 12 ]] && grep -Fxq 'Error: Invariant AcceptedDuplicateMatchesStoredEvent is violated.' "$dir/tlc.log"; then
        echo 'Mutant caught by AcceptedDuplicateMatchesStoredEvent'
        return
    fi
    cat "$dir/tlc.log" >&2
    printf 'Unexpected TLC outcome for %s (%s), exit %s\n' "$cfg" "$variant" "$status" >&2
    exit 1
}

mkdir "$work"/{baseline,accept-all,ignore-action}
cp "$specs"/{RetryFSM,RetryJournal}.tla "$work/baseline/"
journal="$work/baseline/RetryJournal.tla"
if [[ $(grep -Fc 'ELSE IF events[k] = e THEN' "$journal") != 1 ]]; then
    echo 'Expected one queued duplicate equality check in RetryJournal.tla' >&2
    exit 1
fi
sed 's/ELSE IF events\[k\] = e THEN/ELSE IF TRUE THEN/' "$journal" >"$work/accept-all/RetryJournal.tla"
sed 's/ELSE IF events\[k\] = e THEN/ELSE IF [events[k] EXCEPT !.action = e.action] = e THEN/' \
    "$journal" >"$work/ignore-action/RetryJournal.tla"

for model in RetryFSM RetryJournal; do
    for cfg in "$model" "${model}_test"; do
        check_model "$model" "$cfg" baseline
    done
done
for variant in accept-all ignore-action; do
    for cfg in RetryJournal RetryJournal_test; do
        check_model RetryJournal "$cfg" "$variant"
    done
done
