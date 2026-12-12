#!/usr/bin/env bash
set -euo pipefail

TARGET="${1:-}"
if [[ -z "$TARGET" ]]; then
    echo "Usage: $0 <target> [extra-args...]"
    echo "Example: $0 journal_event"
    exit 1
fi
shift || true

cargo fuzz run "$TARGET" \
    --target x86_64-unknown-linux-gnu \
    -- \
    -len_control=1 \
    -minimize_contribs=1 \
    "$@"
