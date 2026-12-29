#!/usr/bin/env bash
# A hand-written copy of production code cannot be kept honest by comparing
# text. This gate therefore refuses every copy and every assumed contract:
# a proof must compile the production file itself.
set -euo pipefail
export LC_ALL=C
# Keep the reporting loop in this shell so its failure count survives the pipe.
shopt -s lastpipe

root="${1:-$(git rev-parse --show-toplevel)}"
cd "$root"
proofs=verification/verus
findings=0

report() {
    printf 'DRIFT: %s\n' "$1" >&2
    findings=$((findings + 1))
}

[[ -d $proofs ]] || { printf 'Missing directory: %s\n' "$proofs" >&2; exit 2; }

find "$proofs" crates contracts \( -path '*/production_inner/*' -o -path "$proofs/extern_*" \
    -o \( -path '*/verification/verus/*' -a ! -path "$proofs/*" \) -o -path 'contracts/verus/*.rs' \) \
    -type f -name '*.rs' ! -path '*/target/*' ! -path '*/parked/*' -print0 | sort -z |
while IFS= read -r -d '' file; do
    report "$file is outside the proofs that compile production code"
done

checked=0
for proof in "$proofs"/*.rs; do
    checked=$((checked + 1))
    # The gate_preflight theorem is named admit. Strip only the declaration
    # prefix, leaving every call (even on the same line) visible to the scan.
    code=$(sed -E 's#//.*##; s/^[[:space:]]*fn[[:space:]]+admit[[:space:]]*\(/fn (/' "$proof")
    if grep -Eq 'assume_specification|external_body|verifier::external|external_type_specification|admit[[:space:]]*\(|assume[[:space:]]*\(|axiom' <<<"$code"; then
        report "$proof assumes a contract that no proof checks"
    fi
    grep -Eq '^#\[path = "\.\./\.\./crates/[^"]+/src/[^"]+\.rs"\]|^mod [a-z_]+;' <<<"$code" ||
        report "$proof compiles no production file"
done
(( checked > 0 )) || report "no proof was found"

if (( findings > 0 )); then
    exit 1
fi
printf 'Proofs that compile production code and assume nothing: %d\n' "$checked"
