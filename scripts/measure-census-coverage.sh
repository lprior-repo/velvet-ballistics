#!/usr/bin/env bash
# Runs every replay that the census names, with coverage, and compares the
# functions it enters with census_executed.tsv. With --write it replaces the
# ledger instead. Needs the llvm-tools component of the pinned toolchain.
# Packages can be narrowed for a partial look: CENSUS_PACKAGES="vb_core".
set -euo pipefail
# `comm` must compare names using exactly the order used by `sort`.
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
cd "$root"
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

cargo run --quiet --locked -p velvet-ballistics-workspace-tests --bin dst -- census-claims > "$work/claims"
cut -f1 "$work/claims" | LC_ALL=C sort -u > "$work/replays"

build=()
for package in $packages; do build+=(-p "$package"); done
compile_tests() {
    RUSTFLAGS='-Cinstrument-coverage' LLVM_PROFILE_FILE="$work/build-%p.profraw" \
        CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/census-coverage" \
        cargo test --locked --no-run --message-format=json "$@"
}
compile_tests "${build[@]}" > "$work/build.json"
if [[ -z ${CENSUS_PACKAGES:-} ]]; then
    # Four replays live in workspace integration tests, not product crates.
    compile_tests -p velvet-ballistics-workspace-tests \
        --test handled_failure_crash_matrix --test recovery_cuts \
        --test vb_7x0ol_probe_registered_executor >> "$work/build.json"
fi
# Cargo also builds the production CLI for integration tests. Its target.test
# is true, but only profile.test identifies a binary that accepts --list.
grep -E '"profile":\{[^}]*"test":true[,}]' "$work/build.json" |
    grep -o '"executable":"[^"]*"' | cut -d'"' -f4 | LC_ALL=C sort -u > "$work/binaries"

: > "$work/hits"
: > "$work/measured"
while IFS= read -r binary; do
    LLVM_PROFILE_FILE="$work/list-%p.profraw" "$binary" --list 2>/dev/null |
        sed -n 's/: test$//p' | LC_ALL=C sort -u > "$work/tests"
    while IFS= read -r replay; do
        rm -f "$work/run.profraw"
        LLVM_PROFILE_FILE="$work/run.profraw" "$binary" --exact "$replay" --test-threads=1 > "$work/run.log" 2>&1 || {
            cat "$work/run.log" >&2
            echo "$replay failed, so it covers nothing" >&2
            exit 1
        }
        "$tools/llvm-profdata" merge -sparse "$work/run.profraw" -o "$work/run.profdata"
        # In lcov, FNDA lines carry counts by name and FN lines carry the start line.
        "$tools/llvm-cov" export -format=lcov -instr-profile="$work/run.profdata" "$binary" |
            awk -v OFS='\t' -v replay="$replay" -v root="$root/crates/" '
                /^SF:/ { file = substr($0, 4); keep = index(file, root) == 1
                    file = substr(file, length(root) + 1); sub("/src/", "/", file); delete line; next }
                !keep { next }
                /^FN:/ { split(substr($0, 4), part, ","); at = part[1]
                    name = $0; sub(/.*,/, "", name); line[name] = at; next }
                /^FNDA:/ { split(substr($0, 6), part, ","); name = part[2]
                    if (part[1] > 0 && (name in line)) print replay, file, line[name] }' >> "$work/hits"
        echo "$replay" >> "$work/measured"
    done < <(comm -12 "$work/replays" "$work/tests")
done < "$work/binaries"

LC_ALL=C sort -u "$work/measured" -o "$work/measured"
missing=$(comm -23 "$work/replays" "$work/measured")
if [[ -n $missing ]]; then
    printf 'No test binary holds the census replay %s\n' $missing >&2
    [[ -n ${CENSUS_PACKAGES:-} ]] || exit 1
fi
awk -v root="$root" -f scripts/census-coverage-rows.awk "$work/claims" "$work/hits" | LC_ALL=C sort > "$work/rows"

if [[ ${1:-} == --write ]]; then
    [[ -z $missing ]] || { echo 'a partial measurement cannot be written' >&2; exit 1; }
    { printf 'measured\t%s\n' "$(git rev-parse HEAD)"; cat "$work/rows"; } > "$ledger"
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
