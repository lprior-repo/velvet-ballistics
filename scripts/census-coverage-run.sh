# Sourced by measure-census-coverage.sh and its libtest regression test.
run_replay() {
    local binary=$1 replay=$2
    rm -f "$work/run.profraw" || return 1
    # libtest exits successfully even for an ignored or unmatched selector.
    if ! LLVM_PROFILE_FILE="$work/run.profraw" "$binary" --exact "$replay" \
            --test-threads=1 --format pretty > "$work/run.log" 2> "$work/run.err" ||
        ! grep -Fxq "test $replay ... ok" "$work/run.log" ||
        ! grep -q '^test result: ok\. 1 passed; 0 failed; 0 ignored;' "$work/run.log" ||
        [[ ! -s $work/run.profraw ]]; then
        cat "$work/run.log" "$work/run.err" >&2
        echo "$replay did not pass exactly once with coverage" >&2
        return 1
    fi
}
