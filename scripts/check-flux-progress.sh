#!/usr/bin/env bash
# Standalone: no Cargo or workspace-wide proof build.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$root"
work=$(mktemp -d "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}/flux-progress.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export TMPDIR=$work LC_ALL=C
suite=verification/flux/progress.rs
worker=crates/vb_runtime/src/runtime/checkpoint_worker
progress=$worker/progress.rs
due=crates/vb_runtime/src/shard/checkpoint_due.rs
pins=verification/verus/callers/checkpoint_due.rs
grep -Fxq 'mod progress;' "$worker.rs"
grep -Fxq 'use progress::Progress;' "$worker.rs"
# Compare entire caller bodies, including the Stored/TooLarge branches.
for method in step begin remember; do
    sed -n "/^    fn $method(/,/^    }$/p" "$worker.rs" > "$work/caller"
    test -s "$work/caller"
    sed -n "/^        fn $method(/,/^        }$/p" "$pins" | sed 's/^    //' | cmp - "$work/caller"
done
rustc --edition 2024 --test "$suite" -o "$work/tests"
"$work/tests"
args=(--edition 2024 --crate-type lib --cfg flux -A dead_code -Fsolver=z3 -Fsummary=on
      -Fcheck-overflow=strict -Ftimings -Fdump-fhir)
check() { (cd "$work" && flux "${args[@]}" "$@"); }
positive() {
    local name=$1 checked=$2 trusted=$3
    check "$4" > "$work/$name.log" 2>&1 || { cat "$work/$name.log" >&2; return 1; }
    sed -E $'s/\x1b\\[[0-9;]*m//g' "$work/$name.log" |
        grep -F "summary. 10 functions processed: $checked checked; $trusted trusted; 0 ignored."
    # Only expansion changes the inherent impl ordinal (four derived impls).
    grep -H '^fn(' "$work/log/$name."*.fhir |
        sed -E "s|^.*/$name\\.||;s/\\{impl#[0-9]+\\}-//;s/\\.fhir:/ /" |
        sort | diff -u verification/flux/progress.signatures -
    jq -r '.functions[].def_path' "$work/log/$name-timings.json" | sort > "$work/$name.paths"
}
positive progress 8 2 "$root/$suite"
# Flux 4d329f2 automatically trusts derives. Recheck rustc's actual expansion,
# granting only the compiler's exact TrivialClone marker its required lint.
check -Zunpretty=expanded "$root/$suite" > "$work/source.rs"
test "$(grep -c 'unsafe ' "$work/source.rs")" = 1
sed -e '/^#!\[feature(register_tool, custom_inner_attributes)\]$/d' \
    -e '/^#!\[register_tool(flux\(_tool\)\?)\]$/d' \
    -e 's/^#!\[forbid(unsafe_code)\]$/#![feature(trivial_clone, derive_clone_copy)]\n#![deny(unsafe_code, unfulfilled_lint_expectations)]/' \
    -e '/^    unsafe impl ::core::clone::TrivialClone for Progress { }$/i\    #[expect(unsafe_code)]' \
    "$work/source.rs" > "$work/expanded.rs"
positive expanded 10 0 "$work/expanded.rs"
{
    cat "$work/progress.paths"
    echo '<progress::Progress as std::clone::Clone>::clone'
    echo '<progress::Progress as std::default::Default>::default'
} | sort | diff -u "$work/expanded.paths" -

rustc --edition 2024 scripts/dst-replace.rs -o "$work/replace"
cp --parents "$suite" "$progress" "$due" "$work"
mutant() {
    local name=$1 from=$2 to=$3
    "$work/replace" "$progress" "$work/$progress" "$from" "$to"
    if check "$work/$suite" --error-format=json > "$work/$name.log" 2>&1; then
        echo "Flux accepted $name" >&2
        return 1
    fi
    jq -Rse --arg file "$progress" --arg changed "$to" '
        split("\n") | map(fromjson?) | any(.level == "error" and
            .message == "refinement type error" and any(.spans[]?;
                .is_primary and (.file_name | endswith($file)) and
                any(.text[]?; .text | contains($changed))))' "$work/$name.log" >/dev/null || {
        cat "$work/$name.log" >&2
        return 1
    }
    echo "Flux rejected $name"
}
mutant reversed_max '    if left > right' '    if left < right'
mutant missing_oversize 'high_water(self.saved, self.too_large)' 'self.saved'
mutant duplicate_attempt 'rows > self.attempted' 'rows >= self.attempted'
mutant attempt_as_save 'self.interval_base()' 'self.attempted'
mutant disabled_interval 'every, true)' '1, true)'
for field in saved attempted too_large; do
    mutant "regress_$field" "self.$field = high_water(self.$field, rows);" "self.$field = rows;"
done
mutant oversize_as_save 'self.too_large = high_water' 'self.saved = high_water'
mutant attempt_as_publish 'self.attempted = high_water' 'self.saved = high_water'
mutant publish_changes_attempt 'self.saved = high_water' 'self.attempted = high_water'
# Preserve the right new watermark but corrupt an unrelated field.
mutant publish_resets_backoff 'self.saved = high_water' 'self.attempted = 0; self.saved = high_water'
mutant attempt_resets_oversize 'self.attempted = high_water' 'self.too_large = 0; self.attempted = high_water'
mutant oversize_resets_save 'self.too_large = high_water' 'self.saved = 0; self.too_large = high_water'
