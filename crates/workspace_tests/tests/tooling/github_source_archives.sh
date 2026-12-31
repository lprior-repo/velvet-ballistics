#!/usr/bin/env bash
set -euo pipefail

repo=https://github.com/lprior-repo/velvet-ballistics
repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../.." && pwd)
cases=(good-orphan orphan-scrub good-rewritten history-leak forbidden-tip invalid-candidate
  shallow graft replace incomplete-parent incomplete-blob
  tag-mismatch tag-missing mode-zip mode-tar permissions-positive
  content-zip content-tar extra-entry missing-download)

commit_fixture() {
  git -c user.email=fixture@example.invalid -c user.name=Fixture \
    commit-tree "$(git write-tree)" "$@" -m fixture
}

archive() {
  local sha=$1 format=$2
  git -c tar.umask=0022 archive --prefix="repo-$format/" --format="$format" "$sha" > "$FIXTURE_NET/source.$format"
}

archives() {
  archive "$1" zip
  archive "$1" tar.gz
}

fixture_state() {
  mkdir -p "$fixture/repo/scripts" "$fixture/net" "$fixture/bin"
  cp "$repo_root"/scripts/{prepare-public-release,verify-github-source}.sh "$fixture/repo/scripts/"
  unset FIXTURE_PUBLISHED FIXTURE_TAG_MOVE FIXTURE_OTHER
  export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_ALLOW_PROTOCOL=file
  export FIXTURE_NET="$fixture/net" PATH="$fixture/bin:$PATH"
  cd "$fixture/repo"
  git init -q --object-format=sha1
  for required in README.md LICENSE-MIT LICENSE-APACHE Cargo.toml Cargo.lock; do
    printf '%s\n' "$required" > "$required"
  done
  mkdir -p crates/vb-test
  printf 'data' > 'crates/vb-test/with space'
  printf '#!/bin/sh\nexit 0\n' > crates/vb-test/run
  ln -s 'with space' crates/vb-test/link
  git add -f README.md LICENSE-MIT LICENSE-APACHE Cargo.toml Cargo.lock crates
  git update-index --chmod=+x crates/vb-test/run
  sha=$(commit_fixture)
  git update-ref refs/heads/staging "$sha"
  git init -q --bare --object-format=sha1 "$fixture/published.git"
  printf '%s\n' "$fixture/repo/.git/objects" > "$fixture/published.git/objects/info/alternates"
  git config "url.file://$fixture/published.git.insteadOf" "$repo.git"
  : > "$FIXTURE_NET/urls"
  cat > "$fixture/bin/curl" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
while [[ $1 != --output ]]; do shift; done
out=$2; url=$3
printf '%s\n' "$url" >> "$FIXTURE_NET/urls"
case "$url" in
  *.zip) format=zip; move=after-zip;;
  *.tar.gz) format=tar.gz; move=after-tar;;
  *) exit 22;;
esac
if [[ -n ${FIXTURE_PUBLISHED:-} && $url == */archive/refs/tags/v1.* ]]; then
  cp "$FIXTURE_NET/tag/source.$format" "$out"
  if [[ $FIXTURE_TAG_MOVE == "$move" ]]; then
    git -C "$FIXTURE_PUBLISHED" update-ref refs/tags/v1 "$FIXTURE_OTHER"
  fi
else
  cp "$FIXTURE_NET/source.$format" "$out"
fi
SH
  chmod +x "$fixture/bin/curl"
}

preflight() { bash scripts/prepare-public-release.sh --preflight-public-release "$@"; }
check() { bash scripts/prepare-public-release.sh --verify-github-source "$@"; }
expect_refusal() {
  local reason=$1; shift
  if "$@" > "$fixture/out" 2>&1; then
    printf 'Unexpected success: %s\n' "$reason" >&2
    return 1
  fi
  grep -Fq -- "$reason" "$fixture/out" || { cat "$fixture/out" >&2; return 1; }
}

expect_history_refusal() {
  expect_refusal "$1" preflight "$2"
  expect_refusal "$1" check "$2"
  expect_refusal "$1" check "$2" v1
  [[ ! -s $FIXTURE_NET/urls ]]
}

private_commit() {
  mkdir .beads; printf 'private' > .beads/item; git add -f .beads
  blocked=$(commit_fixture "$@")
  git read-tree "$sha"
}

published_tag() {
  git -C "$fixture/published.git" -c user.email=fixture@example.invalid \
    -c user.name=Fixture tag -a v1 "$1" -m 'Reviewed release fixture'
}

expect_exports() {
  local sha=$1
  GIT_ALLOW_PROTOCOL='' preflight "$sha"
  [[ ! -s $FIXTURE_NET/urls ]]
  check "$sha"
  check "$sha" v1
  printf '%s\n' "$repo/archive/$sha.zip" "$repo/archive/$sha.tar.gz" \
    "$repo/archive/refs/tags/v1.zip" "$repo/archive/refs/tags/v1.tar.gz" > "$fixture/expected-urls"
  cmp "$fixture/expected-urls" "$FIXTURE_NET/urls"
}

good-orphan() {
  private_commit
  git update-ref refs/heads/private "$blocked"
  archives "$sha"
  git -C "$fixture/published.git" update-ref refs/tags/v1 "$sha"
  expect_exports "$sha"
}

orphan-scrub() {
  local candidate
  mkdir -p .beads vb-internal/sub
  printf 'private' > .beads/item
  printf 'private' > vb-internal/sub/item
  printf 'private' > crash-test
  git add -f .beads vb-internal crash-test
  candidate=$(commit_fixture -p "$sha")
  git update-ref refs/heads/private "$candidate"
  bash scripts/prepare-public-release.sh --apply-working-tree --force
  [[ -f 'crates/vb-test/with space' ]]
  [[ ! -e .beads && ! -e vb-internal && ! -e crash-test ]]
  candidate=$(commit_fixture)
  [[ $(git rev-parse "$candidate^{tree}") == "$(git rev-parse "$sha^{tree}")" ]]
  GIT_ALLOW_PROTOCOL='' preflight "$candidate"
}

good-rewritten() {
  private_commit -p "$sha"
  git update-ref refs/heads/private "$blocked"
  printf 'reviewed revision\n' >> README.md
  git add README.md
  local reviewed
  reviewed=$(commit_fixture -p "$sha")
  archives "$reviewed"
  published_tag "$reviewed"
  expect_exports "$reviewed"
}

snapshot() {
  GIT_AUTHOR_NAME=Fixture GIT_COMMITTER_NAME=Fixture \
    GIT_AUTHOR_EMAIL=fixture@example.invalid GIT_COMMITTER_EMAIL=fixture@example.invalid \
    bash scripts/prepare-public-release.sh --snapshot-public-release "$@"
}

history-leak() {
  private_commit -p "$sha"
  local clean_merge
  clean_merge=$(commit_fixture -p "$sha" -p "$blocked")
  archives "$clean_merge"
  published_tag "$clean_merge"
  expect_history_refusal "forbidden root .beads in reachable commit $blocked" "$clean_merge"
  local candidate before
  before=$(git show-ref)
  candidate=$(snapshot "$clean_merge")
  [[ $(git rev-list --parents "$candidate") == "$candidate" ]]
  [[ $(git rev-parse "$candidate^{tree}") == "$(git rev-parse "$clean_merge^{tree}")" ]]
  [[ $(git show-ref) == "$before" ]]
  preflight "$candidate"
  expect_history_refusal "forbidden root .beads in reachable commit $blocked" "$clean_merge"
}

forbidden-tip() {
  local root dirty
  for root in vb-internal crash-log; do
    mkdir "$root"; printf 'private' > "$root/item"; git add -f "$root"
    dirty=$(commit_fixture)
    expect_history_refusal "forbidden root $root in reachable commit $dirty" "$dirty"
    expect_refusal "forbidden root $root" snapshot "$dirty"
    git read-tree "$sha"
  done
}

invalid-candidate() {
  local annotated
  git update-ref refs/heads/candidate "$sha"
  git -c user.email=fixture@example.invalid -c user.name=Fixture tag -a local-tag "$sha" -m fixture
  annotated=$(git rev-parse refs/tags/local-tag)
  expect_history_refusal 'Expected the full SHA of a reviewed commit' candidate
  expect_history_refusal 'Expected the full SHA of a reviewed commit' "$annotated"
}

shallow() {
  private_commit -p "$sha"
  local candidate
  candidate=$(commit_fixture -p "$blocked")
  printf '%s\n' "$candidate" > .git/shallow
  expect_history_refusal 'requires a non-shallow repository' "$candidate"
}

graft() {
  private_commit -p "$sha"
  local candidate
  candidate=$(commit_fixture -p "$blocked")
  printf '%s\n' "$candidate" > .git/info/grafts
  expect_history_refusal 'refuses grafts' "$candidate"
}

replace() {
  private_commit -p "$sha"
  local candidate
  candidate=$(commit_fixture -p "$blocked")
  git replace "$blocked" "$sha"
  expect_history_refusal 'refuses replace refs' "$candidate"
}

remove_object() { rm -- ".git/objects/${1:0:2}/${1:2}"; }

incomplete-parent() {
  local candidate
  candidate=$(commit_fixture -p "$sha")
  remove_object "$sha"
  expect_history_refusal 'requires complete reachable ancestry and objects' "$candidate"
}

incomplete-blob() {
  local candidate
  printf 'changed\n' > README.md; git add README.md
  candidate=$(commit_fixture -p "$sha")
  remove_object "$(git rev-parse "$sha:README.md")"
  expect_history_refusal 'requires complete reachable ancestry and objects' "$candidate"
}

tag-mismatch() {
  local other
  other=$(commit_fixture -p "$sha")
  git update-ref refs/tags/v1 "$sha"
  published_tag "$other"
  archives "$sha"
  expect_refusal "Remote tag v1 does not resolve to $sha" check "$sha" v1
  [[ ! -s $FIXTURE_NET/urls ]]
}

tag-missing() {
  git update-ref refs/tags/v1 "$sha"
  git -C "$fixture/published.git" update-ref refs/heads/v1 "$sha"
  expect_refusal 'Cannot resolve remote tag v1' check "$sha" v1
  [[ ! -s $FIXTURE_NET/urls ]]
}

mode_flip() {
  local format=$1 variant
  archives "$sha"
  for variant in drop-exec add-exec nonowner-only; do
    model_archive "$FIXTURE_NET" "$format" "$variant"
    expect_refusal "differs from reviewed export: $repo/archive/$sha.$format" check "$sha"
  done
}

mode-zip() { mode_flip zip; }
mode-tar() { mode_flip tar.gz; }

permissions-positive() {
  model_archive "$FIXTURE_NET" zip permissions
  model_archive "$FIXTURE_NET" tar.gz permissions
  git config tar.umask 0777
  check "$sha"
}

content_change() {
  local format=$1
  archives "$sha"
  model_archive "$FIXTURE_NET" "$format" content
  expect_refusal "differs from reviewed export: $repo/archive/$sha.$format" check "$sha"
}

content-zip() { content_change zip; }
content-tar() { content_change tar.gz; }

extra-entry() {
  archives "$sha"
  private_commit
  archive "$blocked" zip
  expect_refusal "differs from reviewed export: $repo/archive/$sha.zip" check "$sha"
}

missing-download() {
  archive "$sha" zip
  expect_refusal "Could not download source archive: $repo/archive/$sha.tar.gz" check "$sha"
}

model_archive() {
  local phase=$1 format=$2 variant=$3 altered
  git read-tree "$sha"
  case $variant in
    missing) return;;
    match) altered=$sha;;
    content)
      printf 'different file contents' > README.md; git add README.md
      altered=$(commit_fixture);;
    drop-exec)
      git update-index --chmod=-x crates/vb-test/run
      altered=$(commit_fixture);;
    add-exec)
      git update-index --chmod=+x 'crates/vb-test/with space'
      altered=$(commit_fixture);;
    permissions|nonowner-only)
      mkdir "$fixture/tree"
      git -c tar.umask=0022 archive --prefix=package/ "$sha" > "$fixture/input.tar"
      bsdtar -xf "$fixture/input.tar" -C "$fixture/tree"
      chmod 0740 "$fixture/tree/package/crates/vb-test/run"
      if [[ $variant == nonowner-only ]]; then chmod 0650 "$fixture/tree/package/crates/vb-test/run"; fi
      chmod 0600 "$fixture/tree/package/crates/vb-test/with space"
      chmod 0700 "$fixture/tree/package/crates"
      case $format in
        zip) bsdtar --format=zip -cf "$phase/source.$format" -C "$fixture/tree" package;;
        tar.gz) bsdtar -czf "$phase/source.$format" -C "$fixture/tree" package;;
      esac
      rm -r "$fixture/tree"
      return;;
    *) printf 'Unknown archive input: %s\n' "$variant" >&2; exit 1;;
  esac
  git -c tar.umask=0022 archive --prefix="repo-$format/" --format="$format" "$altered" > "$phase/source.$format"
}

model_history() {
  local history=$1
  base=$sha
  case $history in
    orphan) ;;
    rewritten|shallow|graft|replace|missing-parent|missing-blob)
      printf 'clean successor\n' >> README.md; git add README.md
      sha=$(commit_fixture -p "$base")
      ;;
    tip-leak) private_commit; sha=$blocked;;
    second-parent)
      private_commit
      sha=$(commit_fixture -p "$base" -p "$blocked")
      ;;
    *) printf 'Unknown history input: %s\n' "$history" >&2; exit 1;;
  esac
  git update-ref refs/heads/staging "$sha"
}

obscure_history() {
  case $1 in
    shallow) printf '%s\n' "$sha" > .git/shallow;;
    graft) printf '%s\n' "$sha" > .git/info/grafts;;
    replace) git replace "$base" "$(commit_fixture)";;
    missing-parent) remove_object "$base";;
    missing-blob) remove_object "$(git rev-parse "$base:README.md")";;
  esac
}

observe_release() {
  if ! preflight "$sha" > "$fixture/preflight" 2>&1; then return; fi
  git -C "$FIXTURE_PUBLISHED" update-ref refs/heads/release-candidate "$sha"
  if ! check "$sha" > "$fixture/check" 2>&1; then return; fi
  published_tag "$sha"
  git -C "$FIXTURE_PUBLISHED" update-ref refs/fixture/created-tag "$sha"
  if [[ $FIXTURE_TAG_MOVE == before ]]; then
    git -C "$FIXTURE_PUBLISHED" update-ref refs/tags/v1 "$FIXTURE_OTHER"
  fi
  if ! check "$sha" v1 >> "$fixture/check" 2>&1; then return; fi
  git -C "$FIXTURE_PUBLISHED" update-ref refs/fixture/published "$sha"
}

ref_bit() {
  local observed
  if observed=$(git -C "$FIXTURE_PUBLISHED" rev-parse -q --verify "$1" 2>/dev/null) && [[ $observed == "$sha" ]]; then
    printf 1
  else
    printf 0
  fi
}

model_row() (
  local history=$1 sha_zip=$2 sha_tar=$3 tag_zip=$4 tag_tar=$5 move=$6
  local expected="$7 ${8} ${9} ${10} ${11}" observed
  local attempted=0 verified=0 i url base
  fixture=$(mktemp -d)
  trap 'rm -rf -- "$fixture"' EXIT
  fixture_state
  model_history "$history"
  export FIXTURE_PUBLISHED="$fixture/published.git" FIXTURE_TAG_MOVE="$move" FIXTURE_OTHER=''
  if [[ $move != stable ]]; then
    FIXTURE_OTHER=$(commit_fixture -p "$sha")
  fi
  mkdir "$FIXTURE_NET/tag"
  model_archive "$FIXTURE_NET" zip "$sha_zip"
  model_archive "$FIXTURE_NET" tar.gz "$sha_tar"
  model_archive "$FIXTURE_NET/tag" zip "$tag_zip"
  model_archive "$FIXTURE_NET/tag" tar.gz "$tag_tar"
  obscure_history "$history"
  : > "$fixture/check"
  : > "$fixture/expected-urls"
  observe_release
  local -a downloads=("$repo/archive/$sha.zip" "$repo/archive/$sha.tar.gz"
    "$repo/archive/refs/tags/v1.zip" "$repo/archive/refs/tags/v1.tar.gz")
  for i in "${!downloads[@]}"; do
    url=${downloads[i]}
    if grep -Fxq "$url" "$FIXTURE_NET/urls"; then attempted=$((attempted | (1 << i))); fi
    if (( ${10} & (1 << i) )); then printf '%s\n' "$url" >> "$fixture/expected-urls"; fi
    if grep -Fxq "PASS $sha $url" "$fixture/check"; then verified=$((verified | (1 << i))); fi
  done
  observed="$(ref_bit refs/heads/release-candidate) $(ref_bit refs/fixture/created-tag) $(ref_bit refs/fixture/published) $attempted $verified"
  if [[ $observed != "$expected" ]]; then
    printf 'TLC mismatch for %s %s %s %s %s %s: expected [%s], observed [%s]\n' \
      "$history" "$sha_zip" "$sha_tar" "$tag_zip" "$tag_tar" "$move" "$expected" "$observed" >&2
    cat "$fixture/preflight" "$fixture/check" >&2
    return 1
  fi
  diff -u "$fixture/expected-urls" "$FIXTURE_NET/urls"
)

run_model_rows() {
  local row count=0
  local -a fields
  while IFS= read -r row; do
    IFS=$'\t' read -r -a fields <<< "$row"
    if [[ ${#fields[@]} != 11 || ! ${fields[6]} =~ ^[01]$ || ! ${fields[7]} =~ ^[01]$ ||
          ! ${fields[8]} =~ ^[01]$ || ! ${fields[9]} =~ ^([0-9]|1[0-5])$ ||
          ! ${fields[10]} =~ ^([0-9]|1[0-5])$ ]]; then
      printf 'Invalid TLC row: %s\n' "$row" >&2
      exit 1
    fi
    model_row "${fields[@]}"
    count=$((count + 1))
  done < "$1"
  [[ $count -gt 0 ]]
  printf 'PASS %d TLC release decisions against the offline CLI\n' "$count"
}

run_case() (
  fixture=$(mktemp -d)
  trap 'rm -rf -- "$fixture"' EXIT
  fixture_state
  "$1"
  printf 'PASS fixture %s\n' "$1"
)

if [[ ${1:-} == --model-rows && $# == 2 ]]; then
  run_model_rows "$2"
  exit 0
fi
if [[ ${1:-} == --list && $# == 1 ]]; then
  printf '%s\n' "${cases[@]}"
  exit 0
fi
if [[ $# == 0 ]]; then set -- "${cases[@]}"; fi
for selector; do
  for scenario in "${cases[@]}"; do
    if [[ $selector == "$scenario" ]]; then
      run_case "$scenario"
      continue 2
    fi
  done
  printf 'Unknown source archive fixture: %s (use --list)\n' "$selector" >&2
  exit 2
done
