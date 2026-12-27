#!/usr/bin/env bash
set -euo pipefail
version=$(cargo kani --version) || { echo 'cargo kani is required' >&2; exit 1; }
if [[ ${version%%$'\n'*} != 'Kani Rust Verifier 0.69.0 (cargo plugin)' ]]; then
    printf 'Required Kani 0.69.0, found %s\n' "$version" >&2
    exit 1
fi
if [[ $# == 1 && $1 == --version ]]; then
    printf '%s\n' "$version"
    exit 0
fi
args=()
proofs=()
while (($#)); do
    case $1 in
        --harness) proofs+=("${2:?missing proof}"); shift 2 ;;
        list|--harness=*) exit 2 ;;
        *) args+=("$1"); shift ;;
    esac
done
(("${#proofs[@]}" > 0)) || exit 2
limit=${KANI_TIMEOUT_SECONDS:-600}
[[ $limit =~ ^[1-9][0-9]*$ ]] || { echo "Invalid KANI_TIMEOUT_SECONDS" >&2; exit 2; }
log=$(mktemp)
trap 'rm -f "$log"' EXIT
for proof in "${proofs[@]}"; do
    timeout "$limit" cargo kani "${args[@]}" --harness "$proof" 2>&1 | tee "$log"
    grep -Fxq 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.' "$log" || exit 1
done
