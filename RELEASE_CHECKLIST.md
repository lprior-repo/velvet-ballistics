# Release Checklist

Use this checklist before cutting any release of `velvet-ballistics`.

## 1. Version & Changelog Preparation

- [ ] Confirm target version (`X.Y.Z`) follows [Semantic Versioning](https://semver.org/).
- [ ] Update `[workspace.package].version` in `Cargo.toml` (and verify member crates inherit `version.workspace = true`).
- [ ] Update `Cargo.lock` (`cargo check --workspace`) so lockfile versions match `Cargo.toml`.
- [ ] Move finalized entries in `CHANGELOG.md` from `[Unreleased]` into `[X.Y.Z] - YYYY-MM-DD`, and update comparison links at the bottom of `CHANGELOG.md`.
- [ ] Run `./scripts/prepare-public-release.sh` (dry-run audit) and verify no internal tracking/evidence bloat directories, stray crash/log files, or personal host paths (`/home/...`, `/Users/...`) remain in the release tree.

## 2. Tests & Canonical Gate

- [ ] Run the [deterministic simulations](docs/deterministic-simulation.md), including the two-crash matrix. Record the Git revision, seed interval and mutation outcomes. Set `TLA2TOOLS_JAR` to the local TLA+ tools 1.8.0 jar. Ensure Java and Verus are on `PATH`. Linux verification also needs `strace` and GNU grep for the WAL sync check.

  ```bash
  VB_DST_SEED=0 cargo dst verify
  ```

  `cargo dst release` runs 4,096 runtime seeds, 64 strict workflow seeds, the fixed matrices and workspace boundary tests. `verify` also runs the crash, retry, reservation and timer models, Verus mutations and Rust queue and crash mutations. Keep each named result with the Git revision. The retry gate compares 5,296 projected TLA+ transitions with direct and queued journal appends in Fjall.

  Distributed workers cover only the seeded subset. If you split a campaign, [verify all worker reports](docs/deterministic-simulation.md#check-the-collected-results) with `cargo dst verify-shards WORKERS REVISION DIR` under the original seed settings. Retain the job ID and the stdout and exit status of every assigned worker.

  Moon CI and `moon run :ci` include `verify-dst` with the default campaign, `verify-dst-mutants`, `verify-dst-models` and `verify-queue-verus-mutants`. Run the larger campaign above before release.

- [ ] Run the canonical project gate (if `moon` is installed):
  ```bash
  moon ci
  ```
- [ ] Verify build, tests, and benchmark harness compilation individually if needed:
  ```bash
  moon run :check
  moon run :test
  moon run :bench-build
  ```
- [ ] Run the full workspace check, test, and doctest suite:
  ```bash
  cargo check --workspace --all-targets
  cargo test --workspace --all-features
  mkdir -p target
  rustc --edition=2024 -Dwarnings --test verification/all-targets.rs -o target/all-targets-tests
  target/all-targets-tests
  rustc --edition=2024 -Dwarnings verification/all-targets.rs -o target/all-targets
  CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$PWD/target/all-targets" \
    timeout 60m cargo test --locked --workspace --all-targets
  cargo test --doc
  ```

  On x86-64 Linux, Cargo's `--all-targets` includes fuzz binaries marked
  `test = false`. Without a run limit, libFuzzer keeps generating inputs.
  The Rust runner uses the crate root from rustc's dependency file to identify
  native fuzz targets. It passes `-seed=1 -runs=1 -timeout=30` to those targets
  and preserves the arguments and exit status of ordinary tests and benchmarks.
  Compare the `[bounded libFuzzer]` entries with the declared native fuzz targets
  (currently 71 of 97 binaries). Set `RUST_TEST_THREADS` through the environment
  if needed. Run the dedicated fuzz campaign separately.

- [ ] Confirm `release` and `hardened` profiles build cleanly:
  ```bash
  cargo build --workspace --release
  cargo build --workspace --profile hardened
  ```

## 3. Lints & Safety Invariants

- [ ] Run zero-tolerance source linting:
  ```bash
  moon run :lint-src
  ```
- [ ] Run Clippy across the workspace with warnings denied (matching CI and full targets):
  ```bash
  cargo clippy --workspace --lib --bins --examples --all-features -- -D warnings
  cargo clippy --workspace --all-targets -- -D warnings
  ```
- [ ] Verify workspace safety lints in `Cargo.toml` remain intact (`unsafe_code = "forbid"`, `unwrap_used = "forbid"`, `expect_used = "forbid"`, `panic = "forbid"`, `panic_in_result_fn = "forbid"`, `string_slice = "forbid"`, `arithmetic_side_effects = "deny"`, `as_conversions = "deny"`, `indexing_slicing = "deny"`).
- [ ] Verify formatting is clean (`cargo fmt --all --check`).

## 4. Security, Supply-Chain & External Verification Audits

- [ ] Run RustSec advisory audit:
  ```bash
  cargo audit
  ```
- [ ] Run license, ban, and advisory checks against `deny.toml`:
  ```bash
  cargo deny check
  ```
- [ ] If using `cargo-vet`, verify supply-chain audits against `cargo-vet.toml`:
  ```bash
  cargo vet
  ```
- [ ] Confirm no open, unaddressed private security advisories block the release.
- [ ] *(External verification — not executed during the codebase audit)* If formal proof, UB, model-checking, or fuzzing sign-off is required for this release, run **Kani**, **Verus**, **TLC**, **Miri**, and **`cargo-fuzz`** separately on a provisioned verification host and record the results before tagging.

## 5. Public Release Scrubbing & Packaging Verification

- [ ] Review `./scripts/prepare-public-release.sh` dry-run output (and `--print-filter-repo` if scrubbing history or cutting an orphan-branch public release) to strip internal directories (`.beads`, `.evidence`, `evidence`, `to-fix`, `local`, `bd`, `config.yaml`, `RULES-README.md`, `AGENTS.md`, `restate`, root `crash-*`, root `vb-*`) and check whether any other internal files (e.g., `.omp/`, `reports/`) should be excluded.
- [ ] Freeze a **scrubbed commit**, not just a clean attached archive. Record its full SHA (`sha=$(git rev-parse --verify 'HEAD^{commit}')` from the candidate checkout). Review this SHA and **all of its reachable history** (including every merge parent) for anything not intended for publication: tracked files, historical diffs, commit messages and identities. Include `.artifacts/`, `.omp/` and `reports/` in the review. A reviewed orphan root or fully reviewed rewritten history is acceptable; deleting files in the tip is not enough. Run the build and release checks on this SHA, not on its unsanitized parent.
- [ ] Run the **mandatory local ancestry preflight before the first public push**, for both rewritten and orphan releases. Use a complete staging clone; the preflight rejects shallow, grafted, replacement-ref or incomplete views and checks the listed forbidden roots in every reachable commit. This is not a substitute for the manual review. Record the full SHA and the preflight result. Then stage **only that SHA** on one unused branch, without tags. Configure `public` for `https://github.com/lprior-repo/velvet-ballistics.git` and confirm `git remote get-url --push --all public` lists only the intended destination before running:
  ```bash
  stage=release-vX.Y.Z-candidate
  bash scripts/prepare-public-release.sh --preflight-public-release "${sha:?record the reviewed candidate SHA}" &&
    git -c remote.public.mirror=false push --no-follow-tags --recurse-submodules=no public "$sha:refs/heads/$stage"
  ```
  Stop if preflight or staging fails; do not force-push or push other branches or tags.
- [ ] Before tagging, verify **both** [GitHub-generated source archives](https://docs.github.com/en/repositories/working-with-files/using-files/downloading-source-code-archives) from the release repository. Use the recorded staging SHA, not a new `HEAD`:
  ```bash
  bash scripts/prepare-public-release.sh --verify-github-source "$sha"
  ```
  Record the full SHA and successful output for both URLs. The verifier repeats the ancestry preflight and compares the downloads' paths, entry types, file digests, symlink targets and regular-file executable status (not exact permissions) to the Git export. `.gitignore`, an `export-ignore` rule, a local `git archive`, or a clean hand-built asset is not a substitute for checking the downloads. A download failure blocks the release.
- [ ] Dry-run packaging for publishable crates (and the `velvet-ballistics` binary crate):
  ```bash
  cargo package --workspace --locked --exclude velvet-ballistics-fuzz --exclude velvet-ballistics-workspace-tests --allow-dirty
  ```
  The fuzz and workspace test crates are private. Drop `--allow-dirty` once all release commits are finalized on a clean tree.
- [ ] Verify the packaged tarball includes `LICENSE-MIT`, `LICENSE-APACHE`, `README.md`, and excludes unintended local/test artifacts.

## 6. Licenses & Documentation Check

- [ ] Confirm `LICENSE-MIT` and `LICENSE-APACHE` are present at repo root and match `license = "MIT OR Apache-2.0"` in `Cargo.toml`.
- [ ] Confirm `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `README.md`, and `examples/README.md` are up to date with the release milestone, CLI commands, and have no broken local links or host-specific paths.
- [ ] Verify `docs/compiled-ir.md` and rustdoc build without broken intra-doc links:
  ```bash
  cargo doc --workspace --no-deps
  ```

## 7. Tag & GitHub Release

- [ ] Confirm `moon ci` and the section 5 checks passed on the recorded SHA. If a merge or scrub changes the commit, repeat those checks on the new candidate.
- [ ] Create a signed/annotated tag **on that exact SHA**, never on an implicit `HEAD`. Push only the new tag to the same confirmed `public` destination:
  ```bash
  tag=vX.Y.Z
  bash scripts/prepare-public-release.sh --preflight-public-release "$sha" &&
    git tag -a "$tag" "$sha" -m "velvet-ballistics $tag" &&
    git -c remote.public.mirror=false push --no-follow-tags --recurse-submodules=no public "refs/tags/$tag:refs/tags/$tag"
  ```
- [ ] Before publishing the GitHub Release, check its **Source code (zip)** and **Source code (tar.gz)** links by tag, separately from any attached assets:
  ```bash
  bash scripts/prepare-public-release.sh --verify-github-source "$sha" "$tag"
  ```
  Keep both URL results and require a successful command exit: the verifier checks that the remote tag resolves to the recorded SHA both before and after the downloads. Keep the release tag protected from change through publication. Stop if either lookup or download fails; do not silently move a published tag.
- [ ] Create the GitHub Release on `lprior-repo/velvet-ballistics` for tag `vX.Y.Z`:
  - Copy the `[X.Y.Z]` section from `CHANGELOG.md` into the release notes.
  - Attach any release binaries and SHA-256 checksums (if distributing prebuilt binaries).
  - Mark as pre-release if applicable (`0.x` or `-rc.*`).
- [ ] (Optional) If publishing crates to crates.io, publish in dependency order (`cargo publish --locked`).
- [ ] Verify the published GitHub Release page, tag links in `CHANGELOG.md`, and clean post-release state on `main`.
