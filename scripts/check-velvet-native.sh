#!/usr/bin/env bash
# No workflow is executed. Check the bounded compiler and cross-check its evidence.
set -euo pipefail
cd "$(dirname "$0")/.."
kit=docs/velvet-1
package=crates/velvet_compiler
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cargo fmt --check -p velvet-compiler
cargo clippy --locked -p velvet-compiler --all-targets -- -D warnings
cargo test --locked -p velvet-compiler
cargo build --locked -p velvet-compiler -p vb_compile --bin velvet-proof --bin velvet-compiler
target=$(cargo metadata --locked --format-version 1 --no-deps | jq -er .target_directory)
compiler="$target/debug/velvet-compiler"
kernel="$target/debug/velvet-proof"
source scripts/verus-env.sh
for unit in proof/policy proof/coverage privacy/law induction/law reservation; do
    echo "Verifying $unit"
    verus --crate-type lib --no-cheating "$package/src/$unit.rs" -o "$tmp/libunit.rlib"
done
if rg -U 'assume\s*\(|admit\s*\(|assume_specification|assume_termination|external_body|verifier\s*::\s*external|\baxiom\b|exec_spec_unverified' "$package/src"; then
    exit 1
fi
diff -qr "$package/tests/fixtures/contracts" "$kit/general/contracts"
diff -qr "$package/tests/fixtures/examples" "$kit/general/examples"
for file in finite.vl certificate.hex plan.hex manifest.hex; do
    cmp "$package/tests/fixtures/evidence/$file" "$kit/evidence/$file"
done
awk 'FNR==1{start=0} FNR > 300 {print FILENAME, "module exceeds 300 lines"; exit 1}
    /^[ ]*(pub(\([^)]*\))? )?fn / {start=FNR; indent=match($0,/[^ ]/)}
    start && /^ *}$/ && match($0,/[^ ]/)==indent {
        if (FNR-start+1>60) {print FILENAME,start,"function exceeds 60 lines"; exit 1}
        start=0
    }' "$package"/src/*.rs "$package"/src/*/*.rs
jq -er 'to_entries[] | [.key,.value] | @tsv' "$kit/cases.json" >"$tmp/cases"
n=0
while read -r path expected; do
    if text=$("$compiler" structural "$kit/$path" 2>&1); then
        [[ $expected == PASS && $text == PASS ]]
    else
        [[ $text == "E_$expected" && $expected != PASS ]] || { echo "$path: $text, expected $expected"; exit 1; }
    fi
    n=$((n+1))
done <"$tmp/cases"
[[ $n == 48 ]]
echo "expanded syntax: $n exact verdicts"
check_smt(){
    z3 -T:30 "$tmp/goals.smt2" >"$tmp/out"
    awk -v expected="$1" 'NR%2==1 && $0!="sat"{exit 1}
      NR%2==0 && $0!="unsat"{exit 1}
      END {if (NR!=2*expected || expected<1) exit 1}' "$tmp/out"
}
total=0
files=0
for src in "$kit"/general/examples/*.vl; do
    name=$(basename "$src" .vl)
    host="$kit/general/contracts/$name.json"
    if [[ -f "$kit/valid/$name.vl" ]]; then
        "$compiler" expand "$src" | cmp - "$kit/valid/$name.vl"
    fi
    summary=$("$compiler" explain "$src" "$host")
    echo "$name $summary"
    count=$(sed -n 's/.* goals=\([0-9]*\) .*/\1/p' <<<"$summary")
    "$compiler" prove "$src" "$host" >"$tmp/proof"
    "$compiler" verify "$src" "$host" "$tmp/proof" >/dev/null
    "$compiler" affine "$src" "$host" >"$tmp/proof.w"
    "$compiler" goals "$src" "$host" >"$tmp/goals.bin"
    "$kernel" affine "$tmp/proof.w" "$tmp/goals.bin" >/dev/null
    printf x >>"$tmp/proof.w"
    if "$kernel" affine "$tmp/proof.w" "$tmp/goals.bin" 2>/dev/null; then exit 1; fi
    "$compiler" smt "$src" "$host" >"$tmp/goals.smt2"
    check_smt "$count"
    total=$((total+count))
    files=$((files+1))
done
[[ $files == 19 ]]
echo "$files native programs, $total arithmetic implications"
pair=("$kit/general/examples/impact.vl" "$kit/general/contracts/impact.json" "$package/tests/fixtures/envelope.json")
"$compiler" plan "${pair[0]}" "${pair[1]}" >"$tmp/stages"
[[ $(wc -l <"$tmp/stages") == 11 ]]
"$compiler" envelope "${pair[@]}" >"$tmp/env"
"$compiler" envelope-check "${pair[@]}" "$tmp/env"
"$compiler" envelope-smt "${pair[@]}" >"$tmp/goals.smt2"
check_smt "$(grep -c '^(push 1)' "$tmp/goals.smt2")"
z3 -T:10 "$kit/evidence/laws.smt2" >"$tmp/laws"
awk 'NR<=20 && NR%2==0 && $0!="unsat"{exit 1}
    (NR%2==1 || NR>20) && $0!="sat"{exit 1} END{if(NR!=23)exit 1}' "$tmp/laws"
echo 'conditional envelope and portable laws passed'
for name in census review-flow; do
    wf=("$kit/general/examples/$name.vl" "$kit/general/contracts/$name.json")
    "$compiler" induction "${wf[@]}" >"$tmp/table"
    "$compiler" induction-check "${wf[@]}" "$tmp/table"
    "$compiler" induction-smt "${wf[@]}" >"$tmp/goals.smt2"
    check_smt 11
    printf x >>"$tmp/table"
    if "$compiler" induction-check "${wf[@]}" "$tmp/table" 2>/dev/null; then exit 1; fi
done
fixtures=$package/tests/fixtures
audit=("${pair[0]}" "${pair[1]}" "$fixtures/public.json" "$fixtures/relation.json" "${pair[2]}")
"$compiler" audit "${audit[@]}" >"$tmp/bound"
"$compiler" audit-check "${audit[@]}" "$tmp/bound"
printf x >>"$tmp/bound"
if "$compiler" audit-check "${audit[@]}" "$tmp/bound" 2>/dev/null; then exit 1; fi
echo 'nonempty induction tables, finite relation and bound audit passed'
