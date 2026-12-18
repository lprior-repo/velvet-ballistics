#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/seeds"
printf '\002\000\003\000\000\001\000\003\000\000' > "$work/seeds/stale"
printf '\377\377\377\377\000\000\000\000\000\001' > "$work/seeds/limit"
printf '\003\000\002\000\000\001\000\002\000\001' > "$work/seeds/refused"
for name in normalize_ticket record_attempt validate_completion; do
    target=fuzz_retry_$name
    binary=$(cargo rustc --locked -p velvet-ballistics-fuzz --bin "$target" --message-format=json-render-diagnostics -- \
        -Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=3 \
        -Cllvm-args=-sanitizer-coverage-inline-8bit-counters \
        -Cllvm-args=-sanitizer-coverage-pc-table -Cllvm-args=-sanitizer-coverage-trace-compares |
        jq -er --arg target "$target" 'select(.reason == "compiler-artifact" and .target.name == $target and .executable != null) | .executable')
    artifacts="fuzz/artifacts/$target"
    mkdir -p "$artifacts" "$work/$name"
    echo "$target: $binary"
    (
        ulimit -v 1572864
        exec timeout -k 2s 15s "$binary" "$work/$name" "$work/seeds" -seed=83 -runs=4096 \
            -max_len=40 -timeout=2 -rss_limit_mb=1024 -print_final_stats=1 \
            -artifact_prefix="$artifacts/"
    ) 2>&1 | tee "$work/log"
    grep -Eq '^#4096[[:space:]]+DONE[[:space:]]+cov: [1-9][0-9]* ' "$work/log"
    grep -Eq '^stat::number_of_executed_units:[[:space:]]+4096$' "$work/log"
    awk '$1 == "stat::peak_rss_mb:" && $2 ~ /^[0-9]+$/ {seen++; peak=$2}
         END {exit !(seen == 1 && peak <= 1024)}' "$work/log"
done
