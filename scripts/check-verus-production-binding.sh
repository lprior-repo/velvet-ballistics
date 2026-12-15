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

# A verified production body needs no assumed specification. Require both
# the production function and its caller in a complete verification run.
verify_queue_selection() {
    local proof="$1" writer="$REPO_ROOT/crates/vb_storage/src/queue/writer/group"
    local body="$writer/selection.rs"
    # Pin the small, unverified caller as a drift check. Normalize indentation and line breaks.
    # Only selection.rs and the proof itself are checked by Verus.
    python3 - "$writer.rs" "$proof" "$body" <<'PYTHON' || return 1
from pathlib import Path
import re, sys

writer, proof, body = map(Path, sys.argv[1:])
for source in (writer, proof, body):
    if not source.is_file():
        sys.exit(f"ERROR: missing queue source {source}")

def normalized(text):
    return " ".join(text.split())

production = normalized(writer.read_text())
wrapper = normalized(proof.read_text())
if re.search(r"\bpath\s*=", production):
    sys.exit("ERROR: queue writer path override")
if not production.startswith("mod selection; use self::selection::{Selection, select_group};"):
    sys.exit("ERROR: queue selection import mismatch")
expected = normalized("""
pub(super) fn selected_flush_len(
    state: &JournalWriterQueueState,
    batch_size: usize,
) -> Result<usize, JournalError> {
    let mut selected = 0usize;
    while selected < batch_size {
        let Some(item) = state.pending.get(selected) else {
            break;
        };
        let span = queued_event_span(item)?;
        match select_group(selected, span, state.pending.len(), batch_size) {
            Selection::Overflow => return Err(JournalError::QueueCapacity),
            Selection::Invalid => return Err(JournalError::WriteLockPoisoned),
            Selection::Stop => break,
            Selection::Advance(candidate) => selected = candidate,
        }
    }
    Ok(selected)
}
""")
if production.count("fn selected_flush_len(") != 1 or expected not in production:
    sys.exit("ERROR: queue selection wiring mismatch")
target = '#[path = "../../crates/vb_storage/src/queue/writer/group/selection.rs"] mod selection;'
if target not in wrapper or len(re.findall(r"\bpath\s*=", wrapper)) != 1:
    sys.exit("ERROR: queue proof path mismatch")
if "let result = selection::select_group(0, span, pending, 1);" not in wrapper:
    sys.exit("ERROR: queue proof call mismatch")
PYTHON
    verify_production_body queue "$proof" "$body" \
        initial commit retire restart selection::select_group select_and_commit
}

verify_shard_reservations() {
    local proof="$1" budget="$REPO_ROOT/crates/vb_core/src/budget"
    local body="$budget/dimension.rs"
    # The conversion to named resource errors is in Rust outside the proof.
    # Check that those wrappers still call the verified helpers unchanged.
    python3 - "$budget.rs" "$proof" "$body" <<'PYTHON' || return 1
from pathlib import Path
import re, sys

budget, proof, body = map(Path, sys.argv[1:])
for source in (budget, proof, body):
    if not source.is_file():
        sys.exit(f"ERROR: missing reservation source {source}")

def normalized(text):
    return " ".join(text.split())

production = normalized(budget.read_text())
wrapper = normalized(proof.read_text())
# budget.rs also contains a path attribute for its unit tests.
if (production.count("mod dimension;") != 1
        or re.search(r"\bpath\s*=", production.replace('#[path = "budget/tests.rs"] mod tests;', ""))):
    sys.exit("ERROR: reservation production path mismatch")

def require_wrapper(name, expected):
    if production.count(f"fn {name}(") != 1 or normalized(expected) not in production:
        sys.exit("ERROR: reservation wiring mismatch")

for name, error in [("add_dim", "Overflow"), ("sub_dim", "Underflow")]:
    require_wrapper(name, f"""
        pub(super) fn {name}(
            current: u64,
            requested: u64,
            resource: &'static str,
        ) -> Result<u64, AggregateBudgetError> {{
            dimension::{name}(
                current,
                requested,
                AggregateBudgetError::{error} {{ resource }},
            )
        }}
    """)
require_wrapper("check_capacity", """
    pub(super) fn check_capacity(
        resource: &'static str,
        requested: u64,
        available: u64,
    ) -> Result<(), AggregateBudgetError> {
        if !dimension::fits(requested, available) {
            Err(AggregateBudgetError::CapacityExceeded {
                resource,
                requested,
                available,
            })
        } else {
            Ok(())
        }
    }
""")
target = '#[path = "../../crates/vb_core/src/budget/dimension.rs"] mod dimension;'
if target not in wrapper or len(re.findall(r"\bpath\s*=", wrapper)) != 1:
    sys.exit("ERROR: reservation proof path mismatch")
calls = [
    "match dimension::add_dim(current, requested, ())",
    "Ok(total) if dimension::fits(total, limit) => (true, total)",
    "let (accepted, total) = reserve(current, requested, limit);",
    "dimension::sub_dim(total, requested, ())",
]
if any(wrapper.count(call) != 1 for call in calls):
    sys.exit("ERROR: reservation proof call mismatch")
PYTHON
    verify_production_body reservation "$proof" "$body" \
        dimension::add_dim dimension::sub_dim dimension::fits reserve reserve_and_release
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
    python3 -c '
from pathlib import Path
import json, sys

label, proof, *functions = sys.argv[1:]
report = json.load(sys.stdin)
status = report["verification-results"]
required = {Path(proof).stem + "::" + f for f in functions}
if not (status["success"] and status["is-verifying-entire-crate"]
        and not status["encountered-error"] and not status["encountered-vir-error"]
        and status["errors"] == 0 and status["verified"] >= len(required)
        and required.issubset(report["func-details"])):
    sys.exit(f"Incomplete {label} production verification")
' "$label" "$proof" "$@" <<<"$result"
}

verify_queue_selection "$VERIFICATION_DIR/queue_crash.rs"
strong_files+=("verification/verus/queue_crash.rs")
verify_shard_reservations "$VERIFICATION_DIR/shard_reservations.rs"
strong_files+=("verification/verus/shard_reservations.rs")

while IFS= read -r -d '' file; do
    rel="${file#${REPO_ROOT}/}"

    if [[ "$rel" == verification/verus/queue_crash.rs || "$rel" == verification/verus/shard_reservations.rs ]]; then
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