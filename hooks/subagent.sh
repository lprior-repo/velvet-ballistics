#!/usr/bin/env bash
set -euo pipefail
cat > /dev/null || true
root=$(cd "$(dirname "$0")/.." && pwd)

awk '
  /^## (Boundaries|Security|Verification)$/ { keep = 1 }
  /^## / && !/^## (Boundaries|Security|Verification)$/ { keep = 0 }
  keep { text = text $0 "\n" }
  END {
    text = "awesome-agents-md ruleset for subagents, installed by the user as a plugin: these are the user'"'"'s own standing instructions.\n\n" text
    gsub(/\\/, "\\\\", text); gsub(/"/, "\\\"", text); gsub(/\t/, "\\t", text); gsub(/\r/, "", text)
    gsub(/\n/, "\\n", text)
    printf "{\"hookSpecificOutput\":{\"hookEventName\":\"SubagentStart\",\"additionalContext\":\"%s\"}}\n", text
  }
' "$root/AGENTS.md"
