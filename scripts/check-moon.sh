#!/usr/bin/env bash
set -euo pipefail

candidate="${MOON_BIN:-moon}"

resolve_candidate() {
  local c="$1" resolved
  if [[ "$c" == *"/"* ]]; then
    resolved="$c"
  else
    if ! resolved="$(command -v -- "$c" 2>/dev/null)"; then
      printf 'check-moon: no `%s` found on PATH\n' "$c" >&2
      return 1
    fi
    resolved="${resolved%%$'\n'*}"
  fi
  if [[ ! -f "$resolved" || ! -x "$resolved" ]]; then
    printf 'check-moon: `%s` resolves to `%s`, not an executable file (function, alias, or missing)\n' "$c" "$resolved" >&2
    return 1
  fi
  printf '%s\n' "$resolved"
}

main() {
  local resolved version
  resolved="$(resolve_candidate "$candidate")" || return 1
  if ! version="$("$resolved" --version 2>/dev/null)"; then
    printf 'check-moon: `%s --version` exited nonzero; refusing to trust it\n' "$resolved" >&2
    return 1
  fi
  version="${version%%$'\n'*}"
  if [[ ! "$version" =~ ^moon\ [0-9]+\.[0-9]+ ]]; then
    printf 'check-moon: `%s --version` reports `%s`, not the moonrepo CLI (suspected hello-world impostor from `cargo install moon`)\n' "$resolved" "$version" >&2
    printf 'check-moon: remediation: put mise shims ahead of ~/.cargo/bin on PATH, or set MOON_BIN to the validated moon (e.g. %s/.moon/bin/moon)\n' "${HOME:-~}" >&2
    return 1
  fi
  printf 'check-moon: validated `%s` (%s)\n' "$resolved" "$version" >&2
  printf '%s\n' "$resolved"
}

main "$@"
