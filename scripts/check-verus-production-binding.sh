#!/usr/bin/env bash

set -euo pipefail

SCRIPT_ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
check_binding() {
    cargo run --quiet --locked --manifest-path "$SCRIPT_ROOT/Cargo.toml" \
        -p velvet-ballistics-workspace-tests --bin dst-verus -- "$@"
}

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

# A verified production body needs no assumed specification. Require both
# the production function and its caller in a complete verification run.
verify_queue_selection() {
    local proof="$1" writer="$REPO_ROOT/crates/vb_storage/src/queue/writer/group"
    local body="$writer/selection.rs"
    local queue="$REPO_ROOT/crates/vb_storage/src/queue"
    check_binding writer "$queue/mod.rs" "$queue/writer.rs" "$queue/writer/flush.rs" || return 1
    # Pin the small, unverified caller as a drift check. Normalize indentation and line breaks.
    # Only selection.rs and the proof itself are checked by Verus.
    check_binding source queue "$writer.rs" "$proof" "$body" || return 1
    verify_production_body queue "$proof" "$body" \
        initial commit retire restart selection::select_group select_and_commit mixed_run_projection
}

verify_shard_reservations() {
    local proof="$1" budget="$REPO_ROOT/crates/vb_core/src/budget"
    local body="$budget/dimension.rs"
    # The conversion to named resource errors is in Rust outside the proof.
    # Check that those wrappers still call the verified helpers unchanged.
    check_binding source reservation "$budget.rs" "$proof" "$body" || return 1
    verify_production_body reservation "$proof" "$body" \
        dimension::add_dim dimension::sub_dim dimension::fits reserve reserve_and_release
}

verify_timer_authority() {
    local proof="$1" shard="$REPO_ROOT/crates/vb_runtime/src/shard"
    local body="$shard/timer_authority.rs"
    check_binding source timer "$shard/mod.rs" "$proof" "$body" || return 1
    verify_production_body timer "$proof" "$body" \
        authority::next_generation authority::matches_generation authority::journal_generation \
        rearm exhausted journal_rearm
}

verify_production_body() {
    local label="$1" proof="$2" body="$3" result
    shift 3
    if grep -Eq 'assume_specification|external_body|verifier::external|assume[[:space:]]*[(]|axiom' "$proof" "$body"; then
        echo "ERROR: unsupported $label proof assumption" >&2
        return 1
    fi
    result=$(verus --no-cheating --crate-type=lib --output-json "$proof") || {
        echo "ERROR: $label Verus invocation failed" >&2
        return 1
    }
    check_binding report "$label" "$proof" "$@" <<<"$result"
}

verify_queue_selection "$VERIFICATION_DIR/queue_crash.rs"
strong_files+=("verification/verus/queue_crash.rs")
verify_shard_reservations "$VERIFICATION_DIR/shard_reservations.rs"
strong_files+=("verification/verus/shard_reservations.rs")
verify_timer_authority "$VERIFICATION_DIR/timer_authority.rs"
strong_files+=("verification/verus/timer_authority.rs")

while IFS= read -r -d '' file; do
    rel="${file#${REPO_ROOT}/}"

    if [[ "$rel" == verification/verus/queue_crash.rs || "$rel" == verification/verus/shard_reservations.rs ||
          "$rel" == verification/verus/timer_authority.rs ]]; then
        continue # Checked unconditionally above, including when the file is missing.
    fi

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
    echo "    3. Verify the production function and its proof directly with Verus"
    echo
    echo "  There is no fourth option. There is no override. There is no allowlist."
    echo "  Hand-written shadow types are NOT proof. They prove nothing."
    echo "  If your spec cannot bind to production, delete it."
fi

if (( ${#vacuum_files[@]} > 0 )); then
    exit 1
fi
exit 0
