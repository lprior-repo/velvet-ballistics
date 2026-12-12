#!/usr/bin/env bash

set -euo pipefail

ROOT="$(pwd -P)"

echo "=== Spelling Gate: velvet-ballistics vs velvet-ballistics ===" >&2

count=0

mapfile -t files < <(
    rtk grep -rl --include='*.rs' \
                 --include='*.toml' \
                 --include='*.yaml' \
                 --include='*.yml' \
                 --include='*.md' \
                 --include='*.sh' \
                 --include='*.py' \
                 'velvet-ballistics' "$ROOT" 2>/dev/null || true
)

for file in "${files[@]}"; do
    case "$file" in
        *'/.beads/'*) continue ;;
        *'/.jj/'*) continue ;;
        *'/.evidence/'*) continue ;;
        *'/evidence/'*) continue ;;
        *'/target/'*) continue ;;
        *'/target_nosccache/'*) continue ;;
        *'/target_debug_clean/'*) continue ;;
        *'/target_clean/'*) continue ;;
        */tests/*) continue ;;
        */benches/*) continue ;;
        */velvet-ballistics-MASTER.md) continue ;;
        */check-spelling-gate.sh) continue ;;
        *'/BIG-ASS-TESTING-TO-FIX.md') continue ;;
        *'final-'*) continue ;;
        *'proof-repair-'*) continue ;;
        *'black-hat-review-'*) continue ;;
        */naming_scan/*) continue ;;
        *'_tests.rs') continue ;;
        *'/vb-'*) continue ;;
        *'/femdation-vb-'*) continue ;;
        *'/go-skill-'*) continue ;;
        *'/holzman-workspace-'*) continue ;;
        *'/pick5-'*) continue ;;
    esac

    while IFS= read -r line; do
        linenum="${line%%:*}"
        linecontent="${line#*:}"

        if [[ "$linecontent" == *'velvet-ballistics-MASTER.md'* ]]; then
            continue
        fi
        if [[ "$linecontent" == *'/home/'*'/velvet-ballistics/'* ]]; then
            continue
        fi
        if [[ "$linecontent" == *'FORBIDDEN_FEATURE_NAMES'* ]]; then
            continue
        fi
        if [[ "$linecontent" == *'velvet-ballistics` is invalid'* ]]; then
            continue
        fi
        if [[ "$linecontent" == *'dolthub.com/'*'velvet-ballistics'* ]]; then
            continue
        fi
        if [[ "$linecontent" == *'velvet-ballistics/v2'* ]]; then
            continue
        fi

        echo "VIOLATION: $file:$linenum: wrong spelling 'velvet-ballistics' (use 'velvet-ballistics')" >&2
        count=$((count + 1))
    done < <(rtk grep -n --include='*.rs' \
                       --include='*.toml' \
                       --include='*.yaml' \
                       --include='*.yml' \
                       --include='*.md' \
                       --include='*.sh' \
                       --include='*.py' \
                       'velvet-ballistics' "$file" 2>/dev/null || true)
done

echo "=== Spelling Gate complete: $count violations ===" >&2

if [[ $count -gt 0 ]]; then
    echo "" >&2
    echo "Hint: The canonical spelling is 'velvet-ballistics'." >&2
    echo "Allowlisted path patterns (excluded entirely):" >&2
    echo "  - .beads/ (bead artifacts and CI output)" >&2
    echo "  - .jj/ (JJ internal state)" >&2
    echo "  - target/ (build artifacts)" >&2
    echo "  - tests/ and benches/ (test/bench clippy is not strict)" >&2
    echo "  - velvet-ballistics-MASTER.md (master contract file)" >&2
    echo "Allowlisted content patterns:" >&2
    echo "  - velvet-ballistics-MASTER.md (reference to master file)" >&2
    echo "  - /home/.*/velvet-ballistics/ (source checkout path, migration artifact)" >&2
    echo "  - FORBIDDEN_FEATURE_NAMES (spelling used as forbid-tag)" >&2
    echo "  - 'velvet-ballistics' is invalid (rule statement)" >&2
    exit 1
fi

exit 0
