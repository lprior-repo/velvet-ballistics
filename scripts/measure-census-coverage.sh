#!/usr/bin/env bash
# Runs every replay that the census names, with coverage, and compares the
# functions it enters with census_executed.tsv. With --write it replaces the
# ledger instead. Requires GNU c++filt with Rust demangling and the pinned
# toolchain's llvm-tools component.
# Packages can be narrowed for a partial look: CENSUS_PACKAGES="vb_core".
set -euo pipefail
# `comm` must compare names using exactly the order used by `sort`.
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
cd "$root"
source scripts/census-coverage-run.sh
if [[ ${1:-} == --write && -n ${CENSUS_PACKAGES:-} ]]; then
    echo 'a partial measurement cannot be written' >&2
    exit 1
fi
# Default to one exact replay at a time. Validate before any instrumented build.
replay_jobs=${CENSUS_REPLAY_JOBS-1}
if [[ ! $replay_jobs =~ ^[1-8]$ ]]; then
    echo 'CENSUS_REPLAY_JOBS must be an integer from 1 to 8' >&2
    exit 2
fi
revision=$(git rev-parse HEAD)
if ! c++filt -s rust _RNvC4demo4test | grep -Eq '^demo(\[[[:xdigit:]]+\])?::test$'; then
    echo 'census requires GNU c++filt with Rust v0 demangling' >&2
    exit 2
fi
ledger=crates/workspace_tests/src/bin/dst/census_executed.tsv
packages=${CENSUS_PACKAGES:-vb_core vb_runtime vb_storage vb_ipc vb_http velvet-ballistics}
tools="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/^host: //p')/bin"
[[ -x $tools/llvm-cov && -x $tools/llvm-profdata ]] || {
    echo 'llvm-tools is not installed: rustup component add llvm-tools' >&2
    exit 2
}
if [[ -n $(git status --porcelain -- crates) ]]; then
    echo 'crates/ has uncommitted changes, so no commit can be named' >&2
    exit 2
fi
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-census.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT

export RUSTFLAGS='-Cinstrument-coverage'
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/census-coverage"
export LLVM_PROFILE_FILE="$work/build-%p.profraw"
cargo run --quiet --locked -p velvet-ballistics-workspace-tests --bin dst -- census-claims > "$work/claims"
cargo run --quiet --locked -p velvet-ballistics-workspace-tests --bin dst -- census-locations > "$work/locations"
cut -f1 "$work/claims" | LC_ALL=C sort -u > "$work/replays"

build=()
for package in $packages; do build+=(-p "$package"); done
compile_tests() {
    cargo test --locked --no-run --message-format=json "$@"
}
# Only these integration targets and the product unit tests own selectors.
# Missing selectors below are fatal, including after any target rename.
compile_tests "${build[@]}" --lib --bins > "$work/build.json"
for package in $packages; do
    case $package in
        vb_runtime) compile_tests -p vb_runtime --test durable_retry_attempt_resume \
            --test query_model >> "$work/build.json" ;;
        vb_storage) compile_tests -p vb_storage --test frame_hydration_model \
            --test startup_discovery_replay --test terminal_checkpoint_batch >> "$work/build.json" ;;
    esac
done
if [[ -z ${CENSUS_PACKAGES:-} ]]; then
    # Cross-crate replays live in workspace integration tests.
    compile_tests -p velvet-ballistics-workspace-tests \
        --test handled_failure_crash_matrix --test recovery_cuts --test redrive_cuts \
        --test owned_continuation_model --test vb_7x0ol_probe_registered_executor \
        --test collect_checkpoint_replay \
        --test runtime_fjall_pending_action_recovery >> "$work/build.json"
fi
# Cargo also builds the production CLI for integration tests. Its target.test
# is true, but only profile.test identifies a binary that accepts --list.
grep -E '"profile":\{[^}]*"test":true[,}]' "$work/build.json" |
    grep -o '"executable":"[^"]*"' | cut -d'"' -f4 | LC_ALL=C sort -u > "$work/binaries"

# Resolve ownership before dispatch: a failing first match must not conceal
# a second binary that also owns the selector.
: > "$work/measured"
: > "$work/jobs"
selectors=()
outputs=()
while IFS= read -r binary; do
    LLVM_PROFILE_FILE="$work/list-%p.profraw" "$binary" --list 2>/dev/null |
        sed -n 's/: test$//p' | LC_ALL=C sort -u > "$work/tests"
    comm -12 "$work/replays" "$work/tests" > "$work/matches"
    while IFS= read -r replay; do
        if grep -Fxq -- "$replay" "$work/measured"; then
            echo "ambiguous replay: $replay" >&2
            exit 1
        fi
        printf '%s\n' "$replay" >> "$work/measured"
        dir=$(mktemp -d "$work/replay.XXXXXXXX")
        selectors+=("$replay")
        outputs+=("$dir")
        printf '%s\0' "$binary" "$replay" "$dir" >> "$work/jobs"
    done < "$work/matches"
done < "$work/binaries"
LC_ALL=C sort -u "$work/measured" -o "$work/measured"
missing=$(comm -23 "$work/replays" "$work/measured")
if [[ -n $missing ]]; then
    printf 'No test binary holds the census replay %s\n' $missing >&2
    [[ -n ${CENSUS_PACKAGES:-} ]] || exit 1
fi

measure_one() {
    # run_replay also uses this selector-local directory for its log and profile.
    local binary=$1 replay=$2 work=$3
    run_replay "$binary" "$replay"
    "$tools/llvm-profdata" merge -sparse "$work/run.profraw" -o "$work/run.profdata"
    # In lcov, FNDA lines carry counts by name and FN lines carry the start line.
    "$tools/llvm-cov" export -format=lcov -instr-profile="$work/run.profdata" "$binary" |
        awk -v OFS='\t' -v replay="$replay" -v root="$root/crates/" '
            /^SF:/ { file = substr($0, 4); keep = index(file, root) == 1
                file = substr(file, length(root) + 1)
                keep = keep && file ~ /^[^/]+\/src\//
                sub("/src/", "/", file); delete line; next }
            !keep { next }
            /^FN:/ { split(substr($0, 4), part, ","); at = part[1]
                name = $0; sub(/.*,/, "", name)
                if (at !~ /^[1-9][0-9]*$/ || (name in line && line[name] != at)) line[name] = 0
                else line[name] = at
                next }
            /^FNDA:/ { split(substr($0, 6), part, ","); name = part[2]
                if (part[1] ~ /^[1-9][0-9]*$/ && line[name] > 0)
                    print replay, file, line[name], name }' |
        c++filt -s rust > "$work/hits"
    rm -f "$work/run.profraw" "$work/run.profdata"
    touch "$work/ok"
}
export -f measure_one run_replay
export root tools
# A worker exits nonzero on any libtest, profile or export error. xargs waits
# for the pool. Collect results in discovery order, not completion order.
failed=0
if [[ -s $work/jobs ]]; then
    xargs -0 -x -n 3 -P "$replay_jobs" bash -euo pipefail -c '
        echo "Measuring $2" >&2
        measure_one "$@" 2>"$3/error"
    ' replay < "$work/jobs" || failed=1
fi
: > "$work/failed"
for index in "${!outputs[@]}"; do
    dir=${outputs[index]}
    [[ ! -s $dir/error ]] || cat "$dir/error" >&2
    if [[ ! -f $dir/ok || ! -f $dir/hits ]]; then
        printf '%s\n' "${selectors[index]}" >> "$work/failed"
    fi
done
if [[ $failed == 1 || -s $work/failed ]]; then
    echo 'Failed census replays, refusing to publish any measurements:' >&2
    cat "$work/failed" >&2
    exit 1
fi
: > "$work/hits"
for dir in "${outputs[@]}"; do
    cat "$dir/hits" >> "$work/hits"
done
awk -v root="$root" -f scripts/census-coverage-rows.awk "$work/claims" "$work/locations" "$work/hits" | LC_ALL=C sort > "$work/rows"

if [[ ${1:-} == --write ]]; then
    [[ -z $missing ]] || { echo 'a partial measurement cannot be written' >&2; exit 1; }
    [[ -s $work/rows ]] || { echo 'no measured claims' >&2; exit 1; }
    if [[ $(git rev-parse HEAD) != "$revision" || -n $(git status --porcelain -- crates) ]]; then
        echo 'source changed during measurement' >&2
        exit 1
    fi
    { printf 'measured\t%s\n' "$revision"; cat "$work/rows"; } > "$work/ledger"
    mv "$work/ledger" "$ledger"
    exit 0
fi
# A claim that the measurement does not show is false. A function that ran and
# is not listed only means that the ledger can be widened.
awk -F'\t' 'NR == FNR { measured[$1] = 1; next } $1 in measured' "$work/measured" \
    <(tail -n +2 "$ledger") | LC_ALL=C sort > "$work/listed"
false_claims=$(comm -23 "$work/listed" "$work/rows")
printf 'Replays measured: %d. Ledger entries confirmed: %d. Entered but not listed: %d.\n' \
    "$(wc -l < "$work/measured")" "$(comm -12 "$work/listed" "$work/rows" | wc -l)" \
    "$(comm -13 "$work/listed" "$work/rows" | wc -l)"
if [[ -n $false_claims ]]; then
    printf 'The replay does not run the function that the ledger lists:\n%s\n' "$false_claims" >&2
    exit 1
fi
