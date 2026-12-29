#!/usr/bin/env bash
# From the repository root: ./fuzz/ipc-query-smoke.sh
# Requires the matching rustc dependency cache, local registry sources and clang compiler-rt.
# Only the current production vb_ipc source gets SanitizerCoverage, never the driver.
set -euo pipefail
cd "$(dirname "$0")"
: "${JCODE_SCRATCH_DIR:?set the scratch root containing vba-ccbcfa875/deps}"
deps=${IPC_DEPS:-"$JCODE_SCRATCH_DIR/vba-ccbcfa875/deps"}
work=$(mktemp -d "$JCODE_SCRATCH_DIR/ipc-query.XXXXXXXX")
echo "IPC query smoke: $work"
mkdir "$work"/{corpus,control,artifacts,tmp,initial}
# The regression runs every named case. Start mutation from just the no-loss case
# so the gate can distinguish discovering new features from replaying the seeds.
cp seeds/ipc_query/no-loss "$work/initial/"
# Missing input bytes default to zero. Make the cursor and correlation mutable.
truncate -s 19 "$work/initial/no-loss"
export TMPDIR="$work/tmp"
shopt -s nullglob

# Fail closed if two builds of a dependency are present.
externs() {
    local name files
    args=(-L "dependency=$deps" -L "dependency=$work")
    for name in "$@"; do
        files=("$deps"/lib"$name"-*.rlib)
        [[ ${#files[@]} == 1 ]] || { echo "Expected one $name rlib in $deps" >&2; return 1; }
        args+=(--extern "$name=${files[0]}")
    done
}

build_driver() {
    local registry=${CARGO_HOME:-$HOME/.cargo}/registry/src
    local arbitrary=("$registry"/*/arbitrary-1.4.2/src/lib.rs)
    local fuzzer=("$registry"/*/libfuzzer-sys-0.4.13/src/lib.rs)
    [[ ${#arbitrary[@]} == 1 && ${#fuzzer[@]} == 1 ]] || {
        echo "Expected cached arbitrary 1.4.2 and libfuzzer-sys 0.4.13 in $registry" >&2
        return 1
    }
    rustc --edition=2021 --crate-type=rlib --crate-name arbitrary "${arbitrary[0]}" \
        -o "$work/libarbitrary.rlib"
    rustc --edition=2018 --crate-type=rlib --crate-name libfuzzer_sys "${fuzzer[0]}" \
        --extern "arbitrary=$work/libarbitrary.rlib" -o "$work/liblibfuzzer_sys.rlib"
}

build_ipc() {
    externs arrayvec byteorder bytes crossbeam_channel mio postcard serde thiserror vb_core vb_runtime
    rustc --edition=2024 --crate-name vb_ipc --crate-type=rlib ../crates/vb_ipc/src/lib.rs \
        "${args[@]}" -Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=3 \
        -Cllvm-args=-sanitizer-coverage-inline-8bit-counters \
        -Cllvm-args=-sanitizer-coverage-pc-table -Cllvm-args=-sanitizer-coverage-trace-compares \
        -o "$work/libvb_ipc.rlib"
}

link_driver() {
    rustc --edition=2024 fuzz_targets/ipc_query.rs "${args[@]}" \
        --extern "libfuzzer_sys=$work/liblibfuzzer_sys.rlib" \
        -C "link-arg=$runtime" -C link-arg=-lstdc++ -o "$work/$1"
}

run() {
    timeout -k 3s 45s "$work/$1" "$work/$2" "$work/initial" \
        -artifact_prefix="$work/artifacts/" -seed=42 -runs=128 -max_len=19 \
        -timeout=3 -max_total_time=40 -rss_limit_mb=512 -print_final_stats=1 \
        2>&1 | tee "$work/$1.log"
    grep -Eq '^stat::number_of_executed_units:[[:space:]]+128$' "$work/$1.log"
}

feedback() {
    awk '
        /Loaded [1-9][0-9]* modules .*inline 8-bit counters/ { counters = 1 }
        /Loaded [1-9][0-9]* PC tables/ { tables = 1 }
        /seed corpus: files: 1 / { seeded = 1 }
        $2 == "INITED" && $3 == "cov:" && $5 == "ft:" { cov = $4 + 0; initial = $6 + 0 }
        $1 == "#128" && $2 == "DONE" && $3 == "cov:" && $4 > cov && $5 == "ft:" { final = $6 + 0 }
        END { exit !(counters && tables && seeded && cov > 0 && initial > 0 && final > initial) }
    ' "$1"
}

runtime=$(clang -print-file-name=libclang_rt.fuzzer-x86_64.a)
[[ -f $runtime ]] || { echo 'Missing clang x86_64 libFuzzer runtime' >&2; exit 1; }
build_driver
# Same harness and seeds with the uninstrumented cached IPC library.
externs vb_core vb_runtime vb_compile postcard tempfile vb_ipc
link_driver baseline
run baseline control
if grep -Eq 'inline 8-bit counters|cov: [1-9]' "$work/baseline.log"; then
    echo 'Unexpected coverage without the source-instrumented IPC library' >&2
    exit 1
fi
build_ipc
externs vb_core vb_runtime vb_compile postcard tempfile
args+=(--extern "vb_ipc=$work/libvb_ipc.rlib")
no_main=$(clang -print-file-name=libclang_rt.fuzzer_no_main-x86_64.a)
rustc --edition=2024 --test tests/ipc_query.rs "${args[@]}" \
    -C "link-arg=$no_main" -C link-arg=-lstdc++ -o "$work/regression"
timeout 30s "$work/regression" --exact framed_queries_preserve_loss_and_cursor | tee "$work/test.log"
grep -Fxq 'test framed_queries_preserve_loss_and_cursor ... ok' "$work/test.log"
link_driver ipc_query
run ipc_query corpus
feedback "$work/ipc_query.log" || { echo 'Missing production IPC feedback' >&2; exit 1; }
