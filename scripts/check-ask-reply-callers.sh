#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
helper=${DST_VERUS:-$PWD/target/debug/dst-verus}
pins=$PWD/verification/verus/callers/ask_reply.rs
body=crates/vb_runtime/src/shard/helpers/ask_reply.rs
caller=crates/vb_runtime/src/shard/lifecycle/chunk_002.rs
check() { "$helper" callers "$1" "$pins" "$1/$body"; }
check "$PWD"
mkdir -p target
scratch=$(mktemp -d "$PWD/target/ask-reply.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
mkdir -p "$scratch/crates/vb_runtime"
cp -R crates/vb_runtime/src "$scratch/crates/vb_runtime/"
check "$scratch"
reject() {
    python3 - "$caller" "$scratch/$caller" "$1" "$2" <<'PY'
from pathlib import Path
import sys
src, dest, before, after = sys.argv[1:]
text = Path(src).read_text()
if text.count(before) != 1:
    sys.exit('mutation site missing or ambiguous: ' + before)
Path(dest).write_text(text.replace(before, after))
PY
    if check "$scratch" >"$scratch/log" 2>&1; then
        echo "survived: $1" >&2
        exit 1
    fi
    grep -Fx "ERROR: validate_ask_answer_request in $caller differs from its pinned use" "$scratch/log"
}
reject 'validate_slot_value_taint(answer.value, answer.taint)' 'validate_slot_value_taint(SlotValue::Null, answer.taint)'
reject 'validate_slot_value_taint(answer.value, answer.taint)' 'validate_slot_value_taint(answer.value, Taint::Secret)'
reject 'secret: answer.taint == Taint::Secret,' 'secret: false,'
reject 'bytes: answer.encoded_len,' 'bytes: 0,'
