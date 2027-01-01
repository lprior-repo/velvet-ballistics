#!/usr/bin/env bash
# Run disjoint, replayable seed windows on one clean Git revision.
set -euo pipefail
if [[ $# != 3 || ! $1 =~ ^[1-9][0-9]{0,8}$ || ! $2 =~ ^[1-9][0-9]{0,8}$ ]]; then
    echo "usage: bash scripts/dst-soak.sh FIRST_WINDOW WINDOW_COUNT NEW_DIRECTORY" >&2
    exit 2
fi
revision=$(git rev-parse --verify HEAD)
state=$(git status --porcelain)
[[ -z $state ]] || { echo 'expected a clean checkout' >&2; exit 1; }
mkdir -- "$3"
out=$(cd -- "$3" && pwd)
export VB_DST_CASES=4096 VB_DST_WORKFLOW_CASES=64
for ((window=$1; window<$1+$2; window++)); do
    dir="$out/$window"
    mkdir -- "$dir"
    export VB_DST_SEED=$((window * VB_DST_CASES))
    export VB_DST_WORKFLOW_SEED=$((window * VB_DST_WORKFLOW_CASES))
    echo "window=$window revision=$revision runtime=$VB_DST_SEED workflow=$VB_DST_WORKFLOW_SEED"
    printf '%s\n' "$revision" > "$dir/revision"
    cargo dst plan 2 > "$dir/plan.json"
    pids=()
    for worker in 0 1; do
        echo "VB_DST_SEED=$VB_DST_SEED VB_DST_CASES=$VB_DST_CASES VB_DST_WORKFLOW_SEED=$VB_DST_WORKFLOW_SEED VB_DST_WORKFLOW_CASES=$VB_DST_WORKFLOW_CASES cargo dst shard 2 $worker" > "$out/$window-$worker.replay"
        (
            status=0
            cargo dst shard 2 "$worker" > "$dir/$worker.stdout" 2> "$dir/$worker.stderr" || status=$?
            echo "$status" > "$dir/$worker.status"
            exit "$status"
        ) &
        pids+=("$!")
    done
    failed=0
    for pid in "${pids[@]}"; do
        wait "$pid" || failed=1
    done
    if ((failed)); then
        echo "Failed window $window. Inspect $dir and replay the failed worker on $revision." >&2
        exit 1
    fi
    cargo dst verify-shards 2 "$revision" "$dir" > "$out/$window.verified.tmp"
    mv "$out/$window.verified.tmp" "$out/$window.verified"
    echo "verified window=$window"
done
