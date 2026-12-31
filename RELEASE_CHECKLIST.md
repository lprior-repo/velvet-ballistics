# Public release checklist

## 1. Confirm the version

Check the workspace version, package dependencies, registry and Git tags.
Finalize the [changelog](CHANGELOG.md) with the release date and review
upgrade, rollback and licensing notes.

## 2. Verify the candidate

Run `cargo fmt --all --check`, `moon run :check`, `moon run :lint-src`,
`cargo test --workspace --all-features` and the
[release simulation](docs/deterministic-simulation.md#check-a-candidate).
Record the toolchain and results. Maintainers with a provisioned external
tracker can run `moon run :remote-tracker` separately.

## 3. Review the public tree

Run `bash scripts/prepare-public-release.sh --dry-run`. Inspect the files and
history for private data and internal evidence. Resolve any findings before
staging. Repeat the checks if the candidate changes.

### Prepare a clean snapshot when private history blocks release

If the reviewed tree is clean but its ancestors contain private files, run
the following in the development clone. The snapshot preserves the exact
tree and starts a new history. Use a public Git identity for the commit.

```bash
source_sha=$(git rev-parse HEAD) &&
sha=$(bash scripts/prepare-public-release.sh --snapshot-public-release "$source_sha") &&
git branch "public-candidate/$sha" "$sha" &&
git worktree add --detach "../velvet-public-$sha" "$sha"
```

Review the snapshot contents and author metadata, then repeat section 2
in that detached worktree. Continue there with the snapshot SHA. The
development branch retains its history and remains unsuitable for export.

## 4. Stage the reviewed commit

From a clean, complete clone, set `sha=$(git rev-parse HEAD)` and run
`bash scripts/prepare-public-release.sh --preflight-public-release "$sha"`.
Confirm the public destination matches the archive verifier. Stage only
that commit on an unused branch without pushing tags or overwriting history.

## 5. Verify commit archives

Run `bash scripts/prepare-public-release.sh --verify-github-source "$sha"`.
Require both the ZIP and tar.gz downloads to pass. Stop on any mismatch.

## 6. Tag the same commit

Set `tag` to the approved version tag. Confirm it is unused, create it on
the reviewed SHA and check that `git rev-parse "$tag^{commit}"` equals
`$sha`. Publish only that tag to the reviewed destination.

## 7. Verify tag archives and publish

Run `bash scripts/prepare-public-release.sh --verify-github-source "$sha" "$tag"`.
Require both tag archives to pass before publishing the release. Attach the
release notes and retain the SHA, tag and verification results.
