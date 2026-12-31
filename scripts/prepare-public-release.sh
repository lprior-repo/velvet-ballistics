#!/usr/bin/env bash

set -euo pipefail
export LC_ALL=C

SCRIPT_NAME="$(basename "$0")"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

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

readonly -a BLOAT_ROOT_GLOBS=(
  "crash-*"
  "vb-*"
)

usage() {
  cat <<EOF
Usage: ${SCRIPT_NAME} [OPTIONS]

Audit and remove committed internal bloat before publishing to a public remote.
Default behavior is a read-only dry-run audit.

Options:
  --dry-run              Show exact file counts and byte sizes to be removed (default).
  --snapshot-public-release SHA
                         Create a parentless commit from exactly the reviewed tree.
                         Print its SHA after preflight. No refs or files are changed.
  --preflight-public-release SHA
                         Before the first public push, check the reviewed full commit
                         SHA and all reachable ancestry for forbidden roots. Local only;
                         does not replace manual review of contents and commit metadata.
  --verify-github-source SHA [TAG]
                         Repeat the ancestry check, then check GitHub's automatic ZIP
                         and tar.gz. With TAG, check the published tag URLs.
                         Read-only; uses git, curl, bsdtar, unzip, and gzip.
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

is_gitlink() {
  local mode
  mode="$(git ls-files -s -- "$@" | awk 'NR==1 {print $1}')"
  [[ "$mode" == "160000" ]]
}

measure_pathspec() {
  local count=0
  local bytes=0

  count="$(git ls-files -z -- "$@" | tr -cd '\0' | wc -c | tr -d ' ')"
  if [[ "$count" -eq 0 ]]; then
    printf '0 0\n'
    return 0
  fi

  if [[ "$count" -eq 1 ]] && is_gitlink "$@"; then
    printf '1 0\n'
    return 0
  fi

  if stat -c '%s' -- "$0" >/dev/null 2>&1; then
    bytes="$(
      git ls-files -z -- "$@" \
        | xargs -0 -r stat -c '%F %s' -- 2>/dev/null \
        | awk '$1 != "directory" { s += $NF } END { printf "%.0f\n", s + 0 }'
    )"
  else
    bytes="$(
      git ls-files -z -- "$@" \
        | xargs -0 -r stat -f '%HT %z' -- 2>/dev/null \
        | awk '$1 != "Directory" { s += $NF } END { printf "%.0f\n", s + 0 }'
    )"
  fi

  printf '%d %s\n' "$count" "${bytes:-0}"
}

collect_root_glob_matches() {
  local pattern="$1"
  local -n _out_ref="$2"
  local f root
  local -A matched=()

  while IFS= read -r -d '' f; do
    root=${f%%/*}
    [[ ! ${matched[$root]+seen} ]] || continue
    matched[$root]=1
    _out_ref+=("$root")
  done < <(git ls-files -z -- ":(glob)${pattern}" ":(glob)${pattern}/**")
}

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
    read -r count bytes < <(measure_pathspec ":(glob)${glob_pat}" ":(glob)${glob_pat}/**")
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

run_apply_working_tree() {
  local cached_only="$1"
  local force="$2"

  if [[ "$force" != "true" ]] && ! git diff --cached --quiet; then
    die "Git index already has staged changes. Commit/stash them first, or re-run with --force."
  fi

  local -a targets=()
  local p
  for p in "${BLOAT_EXACT_PATHS[@]}"; do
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

  local -a tracked_targets=() tracked_files=()
  for p in "${targets[@]}"; do
    if [[ -n "$(git --literal-pathspecs ls-files -- "$p" | sed -n '1p')" ]]; then
      tracked_targets+=("$p")
      while IFS= read -r -d '' f; do
        tracked_files+=("$f")
      done < <(git --literal-pathspecs ls-files -z -- "$p")
    fi
  done

  printf 'Unstaging / removing internal bloat from git index (git rm -rf --cached)...\n'
  git --literal-pathspecs rm -rf --cached --ignore-unmatch -- "${targets[@]}"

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

run_print_filter_repo() {
  cat <<'EOF'
==============================================================================
OPTION A: Scrub Git History with `git filter-repo` (Preserves Commit History)
==============================================================================

WARNING:
  - Always run `git filter-repo` on a FRESH clone, never your primary working
    copy. The rewrite changes commit SHAs and removes `origin`.
  - Install `git-filter-repo` if not present (e.g., `pip install git-filter-repo`
    or your OS package manager).

Step 1 — Create a fresh staging clone:
  git clone --no-local . ../velvet-ballistics-public-scrub
  cd ../velvet-ballistics-public-scrub

Step 2 — Prepare personal-path / email redaction rules and mailmap:
  rules_dir=$(mktemp -d)
  printf '%s\n' 'regex:/home/[A-Za-z0-9._-]+==>/home/<USER>' \
    'regex:/Users/[A-Za-z0-9._-]+==>/Users/<USER>' > "${rules_dir:?}/replace-text"
  : > "$rules_dir/mailmap"
Add any personal emails and internal hostnames to replace-text, one rule per line
(e.g., personal@example.com==>noreply@example.com). Add author/committer identity
rules to mailmap (e.g., Public Name <public-noreply@users.noreply.github.com>
<old-personal@example.com>, on one line).

Step 3 — Remove internal bloat and scrub paths/emails in one rewrite:
  git filter-repo \
    --replace-refs delete-no-add \
    --invert-paths \
    --path .beads \
    --path .evidence \
    --path evidence \
    --path to-fix \
    --path local \
    --path bd \
    --path config.yaml \
    --path RULES-README.md \
    --path AGENTS.md \
    --path restate \
    --path-regex '^crash-[^/]*(/|$)' \
    --path-regex '^vb-[^/]*(/|$)' \
    --replace-text "${rules_dir:?}/replace-text" \
    --replace-message "${rules_dir:?}/replace-text" \
    --mailmap "${rules_dir:?}/mailmap"
Stop if the rewrite fails; do not continue to staging. Clean up temporary rule
files when done:
  rm -f "${rules_dir:?}/replace-text" "$rules_dir/mailmap"
  rmdir "$rules_dir"

Step 4 — Record the candidate SHA and review its entire rewritten history locally:
  sha=$(git rev-parse --verify 'HEAD^{commit}')
  git status
  git log --format=fuller "${sha:?record the reviewed candidate SHA}"
  ./scripts/prepare-public-release.sh
Review reachable files, diffs (including merge changes), messages and identities
for anything private; the automated preflight only knows the listed roots.
Run the release checks on this commit, not on its original private history.

Step 5 — Require a local ancestry preflight BEFORE the first public push:
Add this remote only if absent; confirm the sole push URL before continuing:
  git remote add public https://github.com/lprior-repo/velvet-ballistics.git
  git remote get-url --push --all public
Choose an unused staging branch in the release repository; stop on rejection:
  stage=release-v0.1.0-candidate
  bash scripts/prepare-public-release.sh --preflight-public-release "${sha:?record the reviewed candidate SHA}" &&
    git -c remote.public.mirror=false push --no-follow-tags --recurse-submodules=no public "$sha:refs/heads/$stage"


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

Step 4 — Review tracked files for private content and redact any personal paths:
  git grep -nE '(/home/|/Users/)'
Review any matches; exit 1 means no matches, other failures must be resolved.
Review all staged files too, including anything added in the next step.

Step 5 — Review and commit the scrubbed candidate:
  git add -A
  git status
  git commit -m "chore: initial public release (v0.1.0)"

Step 6 — Record the candidate SHA and confirm it has no parents:
  sha=$(git rev-parse --verify 'HEAD^{commit}')
  git rev-list --parents "${sha:?record the reviewed candidate SHA}"
Expect exactly one line containing only the reviewed SHA. Run the release
checks on this commit, not on the private clone's other branches or tags.

Step 7 — Require a local ancestry preflight BEFORE the first public push:
Add this remote only if absent; confirm the sole push URL before continuing:
  git remote add public https://github.com/lprior-repo/velvet-ballistics.git
  git remote get-url --push --all public
Choose an unused staging branch in the release repository; stop on rejection:
  stage=release-v0.1.0-candidate
  bash scripts/prepare-public-release.sh --preflight-public-release "${sha:?record the reviewed candidate SHA}" &&
    git -c remote.public.mirror=false push --no-follow-tags --recurse-submodules=no public "$sha:refs/heads/$stage"

Both flows stage only the reviewed SHA, without tags. Do not push other refs or
force-push over existing history. Follow RELEASE_CHECKLIST.md sections 5 and 7:
verify both GitHub source archives by commit, tag only that SHA, and verify
both tag downloads before publishing the release.
EOF
}

if [[ ${1:-} == --snapshot-public-release || ${1:-} == --preflight-public-release || ${1:-} == --verify-github-source ]]; then
  mode=$1
  shift
  REPO_ROOT="$(resolve_repo_root)"
  cd "$REPO_ROOT"
  source "$SCRIPT_DIR/verify-github-source.sh"
  case $mode in
    --snapshot-public-release)
      [[ $# == 1 ]] || die 'Usage: --snapshot-public-release SHA'
      export GIT_NO_REPLACE_OBJECTS=1 GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL=''
      [[ $1 =~ ^[0-9a-f]{40}$ && $(git cat-file -t "$1") == commit ]] ||
        die 'Expected the full SHA of a reviewed commit.'
      tree=$(git rev-parse --verify "$1^{tree}")
      candidate=$(git commit-tree "$tree" -m 'Velvet public source snapshot')
      [[ $(git rev-list --parents -1 "$candidate") == "$candidate" &&
         $(git rev-parse "$candidate^{tree}") == "$tree" ]] ||
        die 'Snapshot does not match the reviewed source tree.'
      preflight_public_release "$candidate"
      printf '%s\n' "$candidate"
      ;;
    --preflight-public-release)
      [[ $# == 1 ]] || die 'Usage: --preflight-public-release SHA'
      preflight_public_release "$1"
      printf 'PASS local ancestry preflight %s\n' "$1"
      ;;
    --verify-github-source)
      [[ $# == 1 || ( $# == 2 && -n ${2:-} ) ]] || die 'Usage: --verify-github-source SHA [TAG]'
      verify_github_source "$1" "${2:-}"
      ;;
  esac
  exit 0
fi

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
