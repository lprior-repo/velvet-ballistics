#!/usr/bin/env bash
# Exercise the actual caller checker against isolated IPC source mutations.
set -euo pipefail
cd "$(dirname "$0")/.."
helper=${DST_VERUS:-$PWD/target/debug/dst-verus}
pins=$PWD/verification/verus/callers/frame_size.rs
body=$PWD/crates/vb_ipc/src/frame_size.rs
"$helper" callers "$PWD" "$pins" "$body"
mkdir -p target
scratch=$(mktemp -d "$PWD/target/frame-callers.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
mkdir -p "$scratch/crates/vb_ipc"
cp -R crates/vb_ipc/src "$scratch/crates/vb_ipc/"
command=crates/vb_ipc/src/server/handlers/command.rs
reject() {
    local function=$1 before=$2 after=$3
    python3 - "$command" "$scratch/$command" "$before" "$after" <<'PY'
from pathlib import Path
import sys
src, dest, before, after = sys.argv[1:]
text = Path(src).read_text()
if text.count(before) != 1:
    sys.exit('mutation site missing or ambiguous: ' + before)
Path(dest).write_text(text.replace(before, after))
PY
    if "$helper" callers "$scratch" "$pins" "$scratch/crates/vb_ipc/src/frame_size.rs" >"$scratch/log" 2>&1; then
        echo "survived: $before" >&2
        exit 1
    fi
    grep -Fx "ERROR: $function in $command differs from its pinned use" "$scratch/log" || { cat "$scratch/log"; exit 1; }
}
reject handle_answer_ask 'admitted(answer.len(),' 'admitted(0,'
reject handle_answer_ask 'validate_slot_value(run_id, value, answer_taint)' 'validate_slot_value(run_id, value, Taint::Clean)'
reject handle_complete_action 'admitted(output.len(),' 'admitted(0,'
reject handle_complete_action 'decoded_output.value, decoded_output.taint)' 'decoded_output.value, Taint::Clean)'
