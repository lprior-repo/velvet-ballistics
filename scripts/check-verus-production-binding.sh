#!/usr/bin/env bash

set -euo pipefail

REPO_ROOT="${1:-$(git rev-parse --show-toplevel)}"
VERIFICATION_DIR="${REPO_ROOT}/verification/verus"

if [[ ! -d "${VERIFICATION_DIR}" ]]; then
    echo "ERROR: ${VERIFICATION_DIR} does not exist"
    exit 2
fi


vacuum_files=()
weak_files=()
strong_files=()

extract_path_target() {
    sed -nE 's|^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"([^"]+)".*|\1|p; t quit; b; :quit q' "$1"
}

path_target_is_proof_kernels() {
    local target
    target="$(extract_path_target "$1")"
    [[ "${target}" == *proof_kernels/* ]]
}

while IFS= read -r -d '' file; do
    rel="${file#${REPO_ROOT}/}"

    case "${rel}" in
        */extern_*.rs)
            continue
            ;;
        */production_inner/*)
            continue
            ;;
    esac

    if ! grep -qE '^([[:space:]]*)(pub[[:space:]]*)?proof[[:space:]]+fn[[:space:]]' "${file}"; then
        continue
    fi

    if grep -qE '^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"[^"]*crates/' "${file}" \
       && grep -qE '^[[:space:]]*(pub[[:space:]]+)?assume_specification\[' "${file}"; then
        if path_target_is_proof_kernels "${file}"; then
            weak_files+=("${rel}")
        else
            strong_files+=("${rel}")
        fi
        continue
    fi

    if grep -qE '^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"[^"]*production_inner/' "${file}" \
       && grep -qE '^[[:space:]]*(pub[[:space:]]+)?assume_specification\[' "${file}"; then
        weak_files+=("${rel}")
        continue
    fi

    if grep -qE '^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"extern_[^"]*\.rs"' "${file}"; then
        extern_file="$(grep -oE 'extern_[a-zA-Z0-9_]+\.rs' "${file}" | head -1 || true)"
        if [[ -n "${extern_file}" && -f "${VERIFICATION_DIR}/${extern_file}" ]]; then
            if grep -qE '^[[:space:]]*(pub[[:space:]]+)?assume_specification\[' "${file}"; then
                if grep -qE '^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"[^"]*crates/' "${VERIFICATION_DIR}/${extern_file}" \
                   || grep -qE '^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"[^"]*production_inner/' "${VERIFICATION_DIR}/${extern_file}"; then
                    if path_target_is_proof_kernels "${VERIFICATION_DIR}/${extern_file}"; then
                        weak_files+=("${rel}")
                    elif grep -qE '^[[:space:]]*#\[path[[:space:]]*=[[:space:]]*"[^"]*crates/' "${VERIFICATION_DIR}/${extern_file}"; then
                        strong_files+=("${rel}")
                    else
                        weak_files+=("${rel}")
                    fi
                    continue
                fi
            fi
        fi
    fi

    vacuum_files+=("${rel}")
done < <(find "${VERIFICATION_DIR}" -type f -name '*.rs' -print0)

echo "================================================================"
echo "  Verus production-binding audit (ABSOLUTE — no exceptions)"
echo "================================================================"
printf "  STRONG (direct crates/ binding): %d\n" "${#strong_files[@]}"
printf "  WEAK (production_inner/ mirror): %d\n" "${#weak_files[@]}"
printf "  VACUUM (no production binding):  %d\n" "${#vacuum_files[@]}"
echo

if (( ${#vacuum_files[@]} > 0 )); then
    echo "  VACUUM files — GOD RULE 2 VIOLATION:"
    for f in "${vacuum_files[@]}"; do
        echo "    - ${f}"
    done
    echo
    echo "  Every VACUUM file MUST be fixed. NO EXCEPTIONS."
    echo "  Options:"
    echo "    1. Bind via #[path = \".../crates/.../src/...rs\"] + assume_specification"
    echo "    2. Bind via #[path = \"production_inner/...rs\"] + assume_specification"
    echo "    3. DELETE the file"
    echo
    echo "  There is no fourth option. There is no override. There is no allowlist."
    echo "  Hand-written shadow types are NOT proof. They prove nothing."
    echo "  If your spec cannot bind to production, delete it."
fi

if (( ${#vacuum_files[@]} > 0 )); then
    exit 1
fi
exit 0