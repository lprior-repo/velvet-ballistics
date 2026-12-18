#!/usr/bin/env bash
vb_verus_binary="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)/target/verus-tools/verus-x86-linux/verus"
if [[ -x $vb_verus_binary ]]; then
    verus() {
        if command -v verify-scoped >/dev/null; then
            verify-scoped "$vb_verus_binary" "$@"
        else
            "$vb_verus_binary" "$@"
        fi
    }
fi
