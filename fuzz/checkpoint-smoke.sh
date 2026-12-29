#!/usr/bin/env bash
# From the repository root: ./fuzz/checkpoint-smoke.sh
# LLVM SanitizerCoverage guides mutations. This is not an AddressSanitizer run.
set -euo pipefail

# Require runtime feedback, not merely a successful exit or linked symbols.
check_feedback() {
    awk '
        /Loaded [1-9][0-9]* modules .*inline 8-bit counters/ { counters = 1 }
        /Loaded [1-9][0-9]* PC tables/ { tables = 1 }
        /seed corpus: files: 5 / { seeded = 1 }
        /^#6[[:space:]]+INITED/ && /cov: [1-9][0-9]*/ { initialized = 1 }
        /^#32[[:space:]]+DONE/ && /cov: [1-9][0-9]*/ && /ft: [1-9][0-9]*/ { done = 1 }
        $1 == "stat::number_of_executed_units:" && $2 == 32 { units = 1 }
        $1 == "stat::peak_rss_mb:" && $2 ~ /^[0-9]+$/ && $2 <= 2048 { bounded = 1 }
        END { exit !(counters && tables && seeded && initialized && done && units && bounded) }
    ' "$1" || { echo 'Missing libFuzzer coverage feedback or incomplete smoke run' >&2; return 1; }
}

smoke() {
    local binary=$1 work corpus
    work=$(mktemp -d "$CARGO_TARGET_DIR/smoke.XXXXXXXX")
    corpus=$work/corpus
    mkdir "$corpus" "$work/artifacts" "$work/tmp"
    # Five cut/end pairs. Input size is one control byte plus at most six values.
    printf '\x00\x01\x02\x03' >"$corpus/one-one"
    printf '\x01\x01\x02\x03' >"$corpus/two-two"
    printf '\x02\x01\x02\x03' >"$corpus/one-two"
    printf '\x03\xff\x00\xff\x00\xff\x00' >"$corpus/two-three"
    printf '\x04\x00' >"$corpus/one-three"
    echo "Smoke output: $work"
    TMPDIR="$work/tmp" timeout -k 10s 190s "$binary" "$corpus" \
        -artifact_prefix="$work/artifacts/" -seed=42 -runs=32 -max_len=7 \
        -timeout=30 -max_total_time=180 -rss_limit_mb=2048 -print_final_stats=1 \
        2>&1 | tee "$work/run.log"
    check_feedback "$work/run.log"
}

main() {
    cd "$(dirname "$0")"
    export CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
    export CARGO_TARGET_DIR="$PWD/target/checkpoint-cov"
    export RUSTFLAGS='-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=4 -Cllvm-args=-sanitizer-coverage-inline-8bit-counters -Cllvm-args=-sanitizer-coverage-pc-table -Cllvm-args=-sanitizer-coverage-trace-compares'
    local target=x86_64-unknown-linux-gnu
    cargo build --locked --target "$target" --bin checkpoint_replay
    smoke "$CARGO_TARGET_DIR/$target/debug/checkpoint_replay"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    main
fi
