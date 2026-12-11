#!/usr/bin/env bash
# ==============================================================================
# prepare-public-release.sh
#
# Audits and prepares the velvet-ballistics repository for a clean public
# release by identifying and removing committed internal bloat (issue-tracker
# dumps, verification evidence, local scratch/review files, root fuzz crash
# artifacts, root agent run logs, and empty submodule gitlinks).
#
# SAFE BY DEFAULT:
#   Running with no flags performs a read-only dry-run audit showing exact
#   tracked file counts and byte sizes. No files or git state are modified
#   unless --apply-working-tree (or --cached-only) is explicitly passed.
#
# Usage:
#   ./scripts/prepare-public-release.sh                       # Dry-run audit (default)
#   ./scripts/prepare-public-release.sh --apply-working-tree  # Remove bloat from index & working tree
#   ./scripts/prepare-public-release.sh --cached-only         # Remove bloat from git index only (keep on disk)
#   ./scripts/prepare-public-release.sh --print-filter-repo   # Print git filter-repo & orphan v0.1.0 instructions
#   ./scripts/prepare-public-release.sh -h | --help           # Show usage
# ==============================================================================

set -euo pipefail
export LC_ALL=C

SCRIPT_NAME="$(basename "$0")"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# ------------------------------------------------------------------------------
# Internal bloat targets (relative to repository root)
# ------------------------------------------------------------------------------
# Exact directories, files, and gitlinks to remove:
readonly -a BLOAT_EXACT_PATHS=(
  ".beads"
  ".evidence"
  "evidence"
  "to-fix"
  "local"
  "bd"
  "config.yaml"
  "RULES-README.md"
  "AGENTS.md"
  "restate"
)

# Root-only glob patterns (must NOT recurse into subdirectories):
readonly -a BLOAT_ROOT_GLOBS=(
  "crash-*"
  "vb-*"
)

# ------------------------------------------------------------------------------
# Helpers
# ------------------------------------------------------------------------------
usage() {
  cat <<EOF
Usage: ${SCRIPT_NAME} [OPTIONS]

Audit and remove committed internal bloat before publishing to a public remote.
Default behavior is a read-only dry-run audit.

Options:
  --dry-run              Show exact file counts and byte sizes to be removed (default).
  --apply-working-tree   Run 'git rm -rf --cached' and delete bloat files from the
                         working tree without rewriting git history.
  --cached-only          Only run 'git rm -rf --cached' (unstage/untrack bloat while
                         keeping local copies on disk).
  --force                With --apply-working-tree / --cached-only, proceed even if
                         the git index already has staged changes.
  --print-filter-repo    Print the exact 'git filter-repo --invert-paths' command to
                         scrub bloat and personal paths/emails from git history, plus
                         instructions for a clean orphan-branch v0.1.0 release.
  -h, --help             Show this help message and exit.
EOF
}

die() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

format_bytes() {
  local bytes="${1:-0}"
  awk -v b="$bytes" 'BEGIN {
    if (b >= 1073741824)      printf "%.2f GiB", b / 1073741824;
    else if (b >= 1048576)    printf "%.2f MiB", b / 1048576;
    else if (b >= 1024)       printf "%.2f KiB", b / 1024;
    else                      printf "%d B", b;
  }'
}

resolve_repo_root() {
  local root=""
  root="$(git -C "$SCRIPT_DIR" rev-parse --show-toplevel 2>/dev/null || true)"
  [[ -n "$root" ]] || die "Must be run inside a git repository."
  printf '%s\n' "$root"
}

# Check if a path is tracked as a gitlink (mode 160000).
is_gitlink() {
  local path="$1"
  local mode
  mode="$(git ls-files -s -- "$path" | awk 'NR==1 {print $1}')"
  [[ "$mode" == "160000" ]]
}

# Measure tracked files for a given git pathspec and output: "<count> <bytes>"
# Uses NUL-delimited streams and batched stat calls for speed and filename safety.
measure_pathspec() {
  local pathspec="$1"
  local count=0
  local bytes=0

  count="$(git ls-files -z -- "$pathspec" | tr -cd '\0' | wc -c | tr -d ' ')"
  if [[ "$count" -eq 0 ]]; then
    printf '0 0\n'
    return 0
  fi

  # Gitlinks (e.g. empty submodule 'restate') have 0 tracked file bytes.
  if [[ "$count" -eq 1 ]] && is_gitlink "$pathspec"; then
    printf '1 0\n'
    return 0
  fi

  # Batch-stat tracked files via GNU stat (-c '%s') or BSD stat (-f '%z').
  if stat -c '%s' -- "$0" >/dev/null 2>&1; then
    bytes="$(
      git ls-files -z -- "$pathspec" \
        | xargs -0 -r stat -c '%F %s' -- 2>/dev/null \
        | awk '$1 != "directory" { s += $NF } END { printf "%.0f\n", s + 0 }'
    )"
  else
    bytes="$(
      git ls-files -z -- "$pathspec" \
        | xargs -0 -r stat -f '%HT %z' -- 2>/dev/null \
        | awk '$1 != "Directory" { s += $NF } END { printf "%.0f\n", s + 0 }'
    )"
  fi

  printf '%d %s\n' "$count" "${bytes:-0}"
}

# Append tracked root-only glob matches to an array (passed by name).
collect_root_glob_matches() {
  local pattern="$1"
  local -n _out_ref="$2"
  local f

  # Tracked root-level matches via :(glob), where '*' does not cross '/'
  while IFS= read -r -d '' f; do
    _out_ref+=("$f")
  done < <(git ls-files -z -- ":(glob)${pattern}")
}

# ------------------------------------------------------------------------------
# Mode 1: Dry-run audit
# ------------------------------------------------------------------------------
run_audit() {
  local total_repo_files
  total_repo_files="$(git ls-files -z | tr -cd '\0' | wc -c | tr -d ' ')"

  local total_bloat_files=0
  local total_bloat_bytes=0

  printf '==============================================================================\n'
  printf 'Public Release Bloat Audit (DRY-RUN — no changes made)\n'
  printf 'Repository: %s\n' "$REPO_ROOT"
  printf '==============================================================================\n\n'

  printf '%-22s %12s %14s %12s  %s\n' \
    "TARGET" "TRACKED" "BYTES" "SIZE" "STATUS"
  printf '%-22s %12s %14s %12s  %s\n' \
    "----------------------" "------------" "--------------" "------------" "------------------------"

  local target count bytes human status label
  for target in "${BLOAT_EXACT_PATHS[@]}"; do
    read -r count bytes < <(measure_pathspec "$target")
    human="$(format_bytes "$bytes")"

    if [[ "$count" -gt 0 ]]; then
      if is_gitlink "$target"; then
        status="tracked (empty gitlink)"
      elif [[ -d "$target" ]]; then
        status="tracked dir"
      else
        status="tracked file"
      fi
    elif [[ -e "$target" ]]; then
      status="untracked on disk"
    else
      status="absent"
    fi

    label="$target"
    if [[ -d "$target" ]]; then
      label="${target}/"
    fi

    printf '%-22s %12d %14d %12s  %s\n' \
      "$label" "$count" "$bytes" "$human" "$status"

    total_bloat_files=$((total_bloat_files + count))
    total_bloat_bytes=$((total_bloat_bytes + bytes))
  done

  local glob_pat
  for glob_pat in "${BLOAT_ROOT_GLOBS[@]}"; do
    read -r count bytes < <(measure_pathspec ":(glob)${glob_pat}")
    human="$(format_bytes "$bytes")"

    if [[ "$count" -gt 0 ]]; then
      status="tracked root glob"
    else
      status="no tracked matches"
    fi

    printf '%-22s %12d %14d %12s  %s\n' \
      "${glob_pat} (root)" "$count" "$bytes" "$human" "$status"

    total_bloat_files=$((total_bloat_files + count))
    total_bloat_bytes=$((total_bloat_bytes + bytes))
  done

  local pct="0.00"
  if [[ "$total_repo_files" -gt 0 ]]; then
    pct="$(awk -v b="$total_bloat_files" -v t="$total_repo_files" 'BEGIN { printf "%.2f", (b * 100.0) / t }')"
  fi

  printf '%-22s %12s %14s %12s\n' \
    "----------------------" "------------" "--------------" "------------"
  printf '%-22s %12d %14d %12s  (%s%% of %d tracked files)\n' \
    "TOTAL BLOAT" \
    "$total_bloat_files" \
    "$total_bloat_bytes" \
    "$(format_bytes "$total_bloat_bytes")" \
    "$pct" \
    "$total_repo_files"

  printf '\nNext steps:\n'
  printf '  1. Remove bloat from index & working tree (no history rewrite):\n'
  printf '       ./scripts/%s --apply-working-tree\n' "$SCRIPT_NAME"
  printf '  2. Print history-scrubbing (git filter-repo) & orphan v0.1.0 commands:\n'
  printf '       ./scripts/%s --print-filter-repo\n' "$SCRIPT_NAME"
}

# ------------------------------------------------------------------------------
# Mode 2: Apply to working tree (non-history-rewriting)
# ------------------------------------------------------------------------------
run_apply_working_tree() {
  local cached_only="$1"
  local force="$2"

  if [[ "$force" != "true" ]] && ! git diff --cached --quiet; then
    die "Git index already has staged changes. Commit/stash them first, or re-run with --force."
  fi

  # Build exact list of paths to remove from index and (unless --cached-only) disk.
  local -a targets=()
  local p
  for p in "${BLOAT_EXACT_PATHS[@]}"; do
    # Safety guard: reject empty, absolute, or parent-traversing paths.
    [[ -n "$p" && "$p" != /* && "$p" != *".."* ]] || die "Refusing unsafe target path: $p"
    targets+=("$p")
  done

  local glob_pat
  for glob_pat in "${BLOAT_ROOT_GLOBS[@]}"; do
    collect_root_glob_matches "$glob_pat" targets
  done

  if [[ "${#targets[@]}" -eq 0 ]]; then
    printf 'Nothing to remove.\n'
    return 0
  fi

  # Only tracked paths are ever deleted from disk; untracked or ignored local
  # state (e.g. .beads/, evidence/) is never touched.
  local -a tracked_targets=() tracked_files=()
  for p in "${targets[@]}"; do
    if [[ -n "$(git ls-files -- "$p" | head -n 1)" ]]; then
      tracked_targets+=("$p")
      while IFS= read -r -d '' f; do
        tracked_files+=("$f")
      done < <(git ls-files -z -- "$p")
    fi
  done

  printf 'Unstaging / removing internal bloat from git index (git rm -rf --cached)...\n'
  git rm -rf --cached --ignore-unmatch -- "${targets[@]}"

  if [[ "$cached_only" == "true" ]]; then
    printf '\nDone (--cached-only). Local copies were kept on disk.\n'
  else
    printf '\nRemoving tracked internal bloat from working tree...\n'
    if [[ "${#tracked_files[@]}" -gt 0 ]]; then
      rm -f -- "${tracked_files[@]}"
    fi
    for p in "${tracked_targets[@]}"; do
      if [[ -d "$p" ]]; then
        find "$p" -depth -type d -empty -delete
      fi
    done

    printf 'Working tree cleaned.\n'
  fi

  printf '\nSummary:\n'
  printf '  - Bloat paths removed from the git index (and %s).\n' \
    "$([[ "$cached_only" == "true" ]] && echo "preserved on disk" || echo "deleted from working tree")"
  printf '  - Git history was NOT rewritten.\n'
  printf '  - Review changes with: git status\n'
  printf '  - Commit when ready:   git commit -m "chore: remove internal bloat for public release"\n'
  printf '  - NOTE: Prior commits still contain these blobs. Run --print-filter-repo for\n'
  printf '    history scrubbing or clean orphan-branch v0.1.0 release instructions.\n'
}

# ------------------------------------------------------------------------------
# Mode 3: Print git filter-repo & orphan-branch v0.1.0 instructions
# ------------------------------------------------------------------------------
run_print_filter_repo() {
  cat <<'EOF'
==============================================================================
OPTION A: Scrub Git History with `git filter-repo` (Preserves Commit History)
==============================================================================

WARNING:
  - Always run `git filter-repo` on a FRESH clone, never your primary working
    copy. `git filter-repo` rewrites every commit SHA and removes `origin`.
  - Install `git-filter-repo` if not present (e.g., `pip install git-filter-repo`
    or your OS package manager).

Step 1 — Create a fresh staging clone:
  git clone --no-local . ../velvet-ballistics-public-scrub
  cd ../velvet-ballistics-public-scrub

Step 2 — Prepare personal-path / email redaction rules and mailmap:
  cat <<'RULES' > /tmp/vb-replace-text.txt
  regex:/home/[A-Za-z0-9._-]+==>/home/<USER>
  regex:/Users/[A-Za-z0-9._-]+==>/Users/<USER>
  # Add any personal email addresses or internal hostnames to redact, e.g.:
  # personal@example.com==>noreply@example.com
  RULES

  cat <<'MAILMAP' > /tmp/vb-mailmap.txt
  # Normalize author/committer identities if needed:
  # Public Name <public-noreply@users.noreply.github.com> <old-personal@example.com>
  MAILMAP

Step 3 — Run `git filter-repo` to invert-remove internal bloat and scrub paths/emails:
  git filter-repo \
    --invert-paths \
    --path .beads/ \
    --path .evidence/ \
    --path evidence/ \
    --path to-fix/ \
    --path local/ \
    --path bd/ \
    --path config.yaml \
    --path RULES-README.md \
    --path AGENTS.md \
    --path restate \
    --path-regex '^crash-[^/]+$' \
    --path-regex '^vb-[^/]+$'

  # Scrub personal home paths / emails from remaining tracked files and commit metadata:
  git filter-repo \
    --replace-text /tmp/vb-replace-text.txt \
    --mailmap /tmp/vb-mailmap.txt

  # Clean up temporary rule files:
  rm -f /tmp/vb-replace-text.txt /tmp/vb-mailmap.txt

Step 4 — Verify the scrubbed repository before pushing:
  git status
  git count-objects -vH
  git log --format='%an <%ae>' | sort -u
  git grep -nE '(/home/|/Users/)' || echo "No personal home paths found."
  ./scripts/prepare-public-release.sh

Step 5 — Push to your public remote:
  git remote add public <PUBLIC_REMOTE_URL>
  git push --force --all public
  git push --force --tags public


==============================================================================
OPTION B: Clean Orphan-Branch v0.1.0 Release (Single Clean Initial Commit)
==============================================================================

If you prefer not to publish internal development history at all, publish a
single clean v0.1.0 snapshot on an orphan branch:

Step 1 — Create a fresh staging clone:
  git clone --no-local . ../velvet-ballistics-v0.1.0
  cd ../velvet-ballistics-v0.1.0

Step 2 — Start a history-free orphan branch:
  git checkout --orphan release-v0.1.0

Step 3 — Remove internal bloat from the index and working tree:
  ./scripts/prepare-public-release.sh --apply-working-tree --force

Step 4 — Check for remaining personal paths (replace any remaining `/home/<user>`):
  git grep -nE '(/home/|/Users/)' || echo "No personal home paths found."

Step 5 — Review, commit, and tag v0.1.0:
  git add -A
  git status
  git commit -m "chore: initial public release (v0.1.0)"
  git tag -a v0.1.0 -m "velvet-ballistics v0.1.0"

Step 6 — Verify and push to the public remote:
  git log --oneline
  git count-objects -vH
  git remote add public <PUBLIC_REMOTE_URL>
  git push public release-v0.1.0:main
  git push public v0.1.0
EOF
}

# ------------------------------------------------------------------------------
# Argument parsing
# ------------------------------------------------------------------------------
MODE="dry-run"
CACHED_ONLY="false"
FORCE="false"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      MODE="dry-run"
      ;;
    --apply-working-tree)
      MODE="apply-working-tree"
      ;;
    --cached-only)
      MODE="apply-working-tree"
      CACHED_ONLY="true"
      ;;
    --force)
      FORCE="true"
      ;;
    --print-filter-repo)
      MODE="print-filter-repo"
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "Unknown option: $1 (use --help for usage)"
      ;;
  esac
  shift
done

REPO_ROOT="$(resolve_repo_root)"
cd "$REPO_ROOT"

case "$MODE" in
  dry-run)
    run_audit
    ;;
  apply-working-tree)
    run_apply_working_tree "$CACHED_ONLY" "$FORCE"
    ;;
  print-filter-repo)
    run_print_filter_repo
    ;;
  *)
    die "Invalid mode: $MODE"
    ;;
esac
