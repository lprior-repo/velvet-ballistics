preflight_public_release() (
  local sha=$1 work grafts replacements shallow tree commit root pattern
  local -A checked_trees=()

  export GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL='' GIT_NO_REPLACE_OBJECTS=1
  [[ ! -v GIT_GRAFT_FILE && ! -v GIT_SHALLOW_FILE && ! -v GIT_REPLACE_REF_BASE ]] ||
    die 'Release preflight refuses graft, shallow, or replace overrides.'
  grafts=$(git rev-parse --git-path info/grafts) || die 'Cannot locate the Git graft file.'
  [[ ! -e $grafts && ! -L $grafts ]] || die 'Release preflight refuses grafts.'
  replacements=$(git for-each-ref --format='%(refname)' refs/replace/) || die 'Cannot check for replace refs.'
  [[ -z $replacements ]] || die 'Release preflight refuses replace refs.'
  shallow=$(git rev-parse --is-shallow-repository) || die 'Cannot determine whether the repository is shallow.'
  [[ $shallow == false ]] || die 'Release preflight requires a non-shallow repository.'
  [[ $sha =~ ^[0-9a-f]{40}$ && $(git rev-parse --verify "$sha^{commit}" 2>/dev/null) == "$sha" ]] ||
    die 'Expected the full SHA of a reviewed commit in this repository.'

  git -c core.commitGraph=false rev-list --objects --no-object-names --missing=error "$sha" -- > /dev/null ||
    die 'Release preflight requires complete reachable ancestry and objects.'
  work=$(mktemp -d)
  trap 'rm -rf -- "$work"' EXIT
  git -c core.commitGraph=false rev-list --no-commit-header --format='%T %H' "$sha" -- > "$work/commits" ||
    die 'Cannot enumerate reachable commits.'
  while read -r tree commit; do
    [[ ! ${checked_trees[$tree]+checked} ]] || continue
    checked_trees[$tree]=1
    git ls-tree -z --name-only "$tree" > "$work/roots" || die "Cannot inspect tree of $commit."
    while IFS= read -r -d '' root; do
      for pattern in "${BLOAT_EXACT_PATHS[@]}" "${BLOAT_ROOT_GLOBS[@]}"; do
        [[ $root != $pattern ]] || die "Release preflight found forbidden root $root in reachable commit $commit."
      done
    done < "$work/roots"
  done < "$work/commits"
)

source_manifest() {
  local archive=$1
  bsdtar -tf "$archive" | awk '
    { sub(/\/$/, ""); if ($0 ~ /(^\/|\/\/|(^|\/)\.\.?($|\/))/ || seen[$0]++) exit 1 }
  ' || die 'Invalid source archive member list.'
  bsdtar -cf - --format=mtree --options='!all,type,link,mode,sha256' "@$archive" | awk '
    NF == 0 || $1 == "#mtree" || $1 == "." { next }
    {
      if (sub(/^\.\//, "", $1) != 1) exit 1
      split($1, part, "/"); if (!root) root = part[1]
      if (part[1] != root) exit 1
      if ($1 == root) { if ($0 !~ / type=dir( |$)/) exit 1; next }
      entry = substr($1, length(root) + 2); mode = ""; file = 0
      for (i = 2; i <= NF; i++) {
        if ($i ~ /^mode=/) mode = substr($i, 6)
        else { entry = entry " " $i; if ($i == "type=file") file = 1 }
      }
      if (file) {
        if (mode !~ /^[0-7]+$/) exit 1
        mode = "000" mode
        entry = entry " executable=" (substr(mode, length(mode) - 2, 1) ~ /[1357]/ ? 1 : 0)
      }
      print entry
    }
  ' | sort || die 'Invalid source archive manifest.'
}

require_remote_tag() {
  local repo=$1 tag=$2 sha=$3 remote_sha ref="refs/tags/$2"
  remote_sha=$(git ls-remote --exit-code "$repo.git" "$ref" "$ref^{}" | awk -v ref="$ref" '
    $2 == ref {direct=$1} $2 == ref "^{}" {peeled=$1}
    END {if (!direct) exit 1; print peeled ? peeled : direct}') || die "Cannot resolve remote tag $tag."
  [[ $remote_sha == "$sha" ]] || die "Remote tag $tag does not resolve to $sha."
}

verify_github_source() (
  local sha=$1 tag=$2 repo=https://github.com/lprior-repo/velvet-ballistics
  local work required suffix url ref=$sha
  preflight_public_release "$sha"
  work=$(mktemp -d)
  trap 'rm -rf -- "$work"' EXIT
  if [[ -n $tag ]]; then
    ref="refs/tags/$tag"
    [[ $tag =~ ^[a-zA-Z0-9][a-zA-Z0-9._+/-]*$ ]] && git check-ref-format "$ref" || die 'Invalid release tag.'
    require_remote_tag "$repo" "$tag" "$sha"
  fi
  GIT_NO_LAZY_FETCH=1 GIT_ALLOW_PROTOCOL='' GIT_NO_REPLACE_OBJECTS=1 \
    git -c tar.umask=0022 archive --format=tar --prefix=candidate/ "$sha" > "$work/reference.tar"
  source_manifest "$work/reference.tar" > "$work/expected"
  for required in README.md LICENSE-MIT LICENSE-APACHE Cargo.toml Cargo.lock; do
    awk -v name="$required" '$1 == name && / type=file( |$)/ {ok=1} END {exit !ok}' "$work/expected" ||
      die "Missing required file in candidate export: $required"
  done
  for suffix in zip tar.gz; do
    url="$repo/archive/$ref.$suffix"
    curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --max-time 300 \
      --output "$work/download" "$url" || die "Could not download source archive: $url"
    case $suffix in
      zip) unzip -tq "$work/download" >/dev/null ;;
      tar.gz) gzip -t "$work/download" ;;
    esac
    source_manifest "$work/download" > "$work/actual"
    cmp -s "$work/expected" "$work/actual" || die "Source archive differs from reviewed export: $url"
    printf 'PASS %s %s\n' "$sha" "$url"
  done
  if [[ -n $tag ]]; then
    require_remote_tag "$repo" "$tag" "$sha"
  fi
)
