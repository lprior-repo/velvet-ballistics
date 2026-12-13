#!/usr/bin/env bash
set -euo pipefail
root=$PWD
run=$(mktemp -d "$root/target/release-gates/mutants-XXXXXX")
shards=8
export TMPDIR="$root/target/tmp" RUSTC_WRAPPER= CARGO_BUILD_JOBS=2 CARGO_PROFILE_TEST_DEBUG=0
cargo=(rustup run nightly-2026-04-28 cargo mutants --package vb_core --all-features)
rsync -a --exclude=target --exclude=/.git --exclude=/.jj --exclude=/.moon/cache "$root/" "$run/source/"
(cd "$run/source" && "${cargo[@]}" --list --json) > "$run/all.json"
kani='^crates/vb_core/src/(.*/)?verification/kani/|^crates/vb_core/src/engine/expr_eval/taints/kani_harnesses\.rs:| (in |replace )((kani_harnesses|kani_arbitrary|kani_overflow_guard|frame_kani_harnesses)::|<impl kani::Arbitrary for |CompiledWorkflow::kani_from_parts_unchecked |FiniteF64::_kani_any )'
cargo+=(--exclude 'crates/vb_core/src/**/verification/kani/**' --exclude-re "$kani")
(cd "$run/source" && "${cargo[@]}" --list --json) > "$run/inventory.json"
jq --arg pattern "$kani" '[.[] | select(.name | test($pattern))]' "$run/all.json" > "$run/kani-only.json"
jq -e --slurpfile active "$run/inventory.json" --slurpfile excluded "$run/kani-only.json" '
  sort_by(.name) == (($active[0] + $excluded[0]) | sort_by(.name))
' "$run/all.json" >/dev/null
jq -e 'length > 0 and (map(.name) | length == (unique | length))' "$run/inventory.json" >/dev/null
printf 'Mutation evidence: %s\n' "$run"

pids=()
results=()
for ((i=0; i<shards; i++)); do
    tree="$run/shard-$i"
    results+=("$tree/mutants.out/outcomes.json")
    (
        rsync -a "$run/source/" "$tree/"
        cd "$tree"
        export CARGO_TARGET_DIR="$tree/target"
        timeout 12h "${cargo[@]}" --in-place --timeout 60 --shard "$i/$shards" --sharding round-robin
    ) > "$run/shard-$i.log" 2>&1 &
    pids+=("$!")
done

failed=0
for i in "${!pids[@]}"; do
    if ! wait "${pids[$i]}"; then
        printf 'Mutation shard %s failed; see %s/shard-%s.log\n' "$i" "$run" "$i" >&2
        failed=1
    fi
done

jq -es --slurpfile inventory "$run/inventory.json" --argjson shards "$shards" '
  if length != $shards or any(.[]; .end_time == null or
    ([.outcomes[] | select(.scenario == "Baseline") | .summary] != ["Success"]))
  then error("incomplete shard or failed baseline") else . end |
  [.[].outcomes[] | select(.scenario != "Baseline")] as $results |
  if ($results | map(.scenario.Mutant) | sort_by(.name)) != ($inventory[0] | map(del(.diff)) | sort_by(.name))
  then error("mutation outcomes do not exactly cover the original inventory") else . end |
  ($results | group_by(.summary) | map({key: .[0].summary, value: length}) | from_entries) as $counts |
  if any($results[]; .summary != "CaughtMutant" and .summary != "Unviable")
  then error("mutation gate failed: \($counts)") else $counts end
' "${results[@]}" | tee "$run/summary.json"
exit "$failed"
