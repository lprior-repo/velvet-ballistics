# Release evidence matrix

## 1. Header

| Item | Value |
|---|---|
| Revisions covered | `8fbdb0ad69348e7f782083b1d86c7611f4b1d3a5` (column "8fbdb0ad") and `91094e5acb664dec77e7a5138736060a3de93fde` (column "91094e5a"), and the candidate `a49a525540e4aa8d8af7b0df6b4868d4bddde875` (column "Candidate", section 8), and the candidate `85944d25bf8f3abef14110a8569863da2b715e96` (section 9) |
| origin/main compared against | `91094e5acb664dec77e7a5138736060a3de93fde` (checked immediately before the final commit) |
| Date | 2026-12-15 and 2026-12-16 UTC |
| Machine | 2 vCPU, 7 GB RAM, Linux x86-64, shared with four other agents compiling |
| Toolchain | `rustc 1.97.0-nightly (52b6e2c20 2026-04-27)`, host x86_64-unknown-linux-gnu, LLVM 22.1.2, commit-hash `52b6e2c208b73276ccb36ec0b68456913a801c96`; `cargo 1.97.0-nightly (eb9b60f1f 2026-04-24)`; pinned by `rust-toolchain.toml` as `nightly-2026-04-28` |
| Other tools | `moon 2.6.10` (installed via npm, not used to run tasks), node v22.23.5, ripgrep, flock, strace, java present. NOT installed: cargo-hack, cargo-nextest, cargo-llvm-cov, cargo-deny, cargo-audit, cargo-vet, cargo-fuzz, verus, kani, TLC jar |
| Logs | `evidence/assurance-2026-12-15/baseline-8fbdb0ad/` and `evidence/assurance-2026-12-15/main-91094e5a/`. First line of each log is the exact command; last line is `exit=<code> wall=<seconds> revision=<sha>`. Logs were never edited |
| How gates were run | Moon is installed but its task graph pulls in Beads, Verus and TLC dependencies, so each task's underlying command was run directly (plain `cargo`, not `rustup run`, same pinned toolchain). Commands follow RELEASE_CHECKLIST.md where it gives one |

Status vocabulary: `passing`, `failed`, `running`, `skipped`, `unverified`. A result observed at a different revision, or only claimed in a document, is `unverified` for the revision in question. The "candidate" column is reserved for the lead.

The repository is a shallow clone containing 40 commits (cut at `28c15cfc`), so any revision cited by an older receipt that is not in that range cannot be resolved ("unknown").

### Changes between 8fbdb0ad and 91094e5a

Verified with `git diff --name-status 8fbdb0ad 91094e5a -- crates Cargo.toml Cargo.lock fuzz rust-toolchain.toml .cargo`. No production (non-test) Rust source changed. `Cargo.toml`, `Cargo.lock`, `fuzz/`, `rust-toolchain.toml` and `.cargo/` are byte-identical. The five changed files under `crates/`:

- `crates/vb_runtime/src/runtime_tests/strict_timer_dst.rs` (modified; test module, `runtime.rs` gates `mod tests` with `#[cfg(test)]`)
- `crates/vb_runtime/src/runtime_tests/strict_timer_recovery.rs` (added, `include!`d from `strict_timer_dst.rs`)
- `crates/vb_runtime/tests/fixtures/strict_timer_recovery.txt` (added, 69 lines)
- `crates/workspace_tests/src/bin/dst/required.txt` (one line added)
- `crates/workspace_tests/src/bin/dst/runner/worker.rs` (adds controls `strict-timer-model`, `runtime-models`; DST runner binary in the private test crate)

Outside `crates/`: `.moon/tasks/all.yml`, `docs/deterministic-simulation.md`, new scripts `check-runtime-models.sh`, `check-strict-timer-model.sh`, `strict-timer-oracle.rs`, `timer-graph.rs`, edited `scripts/timer-oracle.rs`, new `specs/StrictTimerRecovery.{tla,cfg}`, edited `specs/tla/{AttemptTracking,RecoveryReplay,ShardOwnership,ShardScheduler}.{tla,cfg}`, and 243 files under `evidence/` (benchmark evidence).

## 2. Matrix

Commands run from the repository root. `cargo` commands use `--locked`. "Candidate" is `a49a5255`; section 8 lists its commands, numbers and logs.

| Gate | Exact command | 8fbdb0ad | 91094e5a | Candidate | Key numbers | Log file (same name in both log directories unless noted) | Notes |
|---|---|---|---|---|---|---|---|
| Formatting | `cargo fmt --all -- --check` | passing | passing | passing | exit 0 | `fmt.log` | |
| Source length | `bash scripts/check-source-length.sh` | passing | passing | passing | over_limit=0 in every category; production scanned 1713 warn 193 (8fbdb0ad), scanned 1715 warn 192 (91094e5a) | `script-check-source-length.log` | |
| Test integrity | `bash scripts/check-test-integrity.sh` | passing | passing | passing | exit 0 | `script-check-test-integrity.log` | |
| Forbidden scan | `bash scripts/forbidden-scan.sh` | failed | failed | unverified | exit 101 | `script-forbidden-scan.log` | Tool failure, see section 6. Not named by RELEASE_CHECKLIST.md or any Moon task |
| No RUSTC_BOOTSTRAP | `bash scripts/check-no-rustc-bootstrap.sh` | passing | passing | passing | exit 0 | `script-check-no-rustc-bootstrap.log` | |
| Panic surface | `bash scripts/check-panic-surface.sh` | passing | passing | passing | exit 0 | `script-check-panic-surface.log` | |
| Ignored fallible results | `bash scripts/check-ignored-fallible-results.sh` | passing | passing | passing | exit 0; fixture self-tests pass | `script-check-ignored-fallible-results.log` | |
| Nightly features | `bash scripts/check-nightly-features.sh` | passing | passing | passing | exit 0 | `script-check-nightly-features.log` | |
| Workspace assertions | `bash scripts/check-workspace-assertions.sh` | passing | passing | passing | exit 0 | `script-check-workspace-assertions.log` | |
| Production-inner drift | `timeout 1200 bash scripts/check-production-inner-drift.sh` | failed | failed | unverified | 8fbdb0ad: 34 mirror files, 33 extern files, 1 drift finding (the native build step) | `script-check-production-inner-drift.log` | Tool failure: `verus` not installed. See section 6 |
| Zero-test guard | `scripts/guard-zero-tests.sh` | unverified | unverified | unverified | | none | A wrapper that needs `-- <cargo test args>`; not a standalone gate. Not exercised |
| Error exhaustiveness | `bash scripts/check-error-exhaustiveness.sh` | unverified | unverified | unverified | | none | Not run: needs a workspace_tests build (`cargo run`); builds were stopped by disk exhaustion |
| Doc taint consistency | `bash scripts/check-doc-taint-consistency.sh` | unverified | unverified | unverified | | none | Same reason as above |
| Safety lints present | `grep` of `Cargo.toml` | passing | unverified | unverified | see section 3 | n/a (inspection) | `Cargo.toml` is byte-identical between the two revisions |
| Public release dry-run | `bash scripts/prepare-public-release.sh --dry-run` | passing | passing | unverified | exit 0 means the audit ran; it reports internal bloat that would ship, see section 5 | `prepare-public-release-dry-run.log` | Read-only |
| Clippy, lib/bins/examples | `cargo clippy --locked --workspace --lib --bins --examples --all-features -- -D warnings` | passing | passing | passing | exit 0 | `clippy-lib-bins-examples.log` | |
| Clippy, all targets | `cargo clippy --locked --workspace --all-targets -- -D warnings` | passing | passing | passing | exit 0 | `clippy-all-targets.log` | |
| Check, all targets | `cargo check --locked --workspace --all-targets` | passing | passing | unverified | exit 0 | `cargo-check-all-targets.log` | |
| Check, all targets and features (`cargo check-all`) | `cargo check --locked --workspace --all-targets --all-features` | passing | passing | unverified | exit 0 | `cargo-check-all-features.log` | `--no-default-features` and `cargo hack` feature powerset not run, see section 4 |
| Compat: workspace_tests targets | `cargo test --locked -p velvet-ballistics-workspace-tests --all-features --test legacy_wire_decoder --test master_wire_contract --test postcard_envelope_wire_tests --test fjall_keyspace_manifest_tests --test restate_postcard_newtype_compat_tests --test run_admission_human_compat --test restate_storage_blackhat_fixture_corpus --test vb_c4hzw_legacy_admission --test vb_c4hzw_historical_replay --test vb_eyij7_migration_regression --test restate_explicit_migration_skeleton_tests --test restate_decode_error_taxonomy_tests` | passing | passing | passing (within the full workspace run) | 210 passed, 0 failed, 0 ignored, identical at both revisions (per-target counts below) | `compat-workspace-tests.log` | |
| Compat: vb_storage lib | `cargo test --locked -p vb_storage --lib --all-features -- compat wire` | passing | passing | passing (within the full workspace run) | 26 passed, 0 failed, 0 ignored, 1993 filtered out | `compat-vb-storage-lib.log` | |
| Compat: vb_http lib | `cargo test --locked -p vb_http --lib --all-features -- wire` | passing | passing | passing (within the full workspace run) | 8 passed, 0 failed, 0 ignored, 147 filtered out | `compat-vb-http-lib.log` | |
| Full workspace tests | 8fbdb0ad: `cargo test --locked --workspace --all-features`; 91094e5a: same with `--no-fail-fast` | failed | failed | passing | No `test result:` line was produced at either revision. Total passed, failed and ignored are therefore unknown | `test-workspace-all-features.log` | not completed (disk exhausted on a 2 vCPU / 7 GB host). Linker `Bus error` / `No space left on device`; classified infrastructure timeout/resource limit. No ignored-test list exists |
| Doc tests | `cargo test --locked --doc --workspace` | failed | unverified | passing | none | `test-doc-workspace.log` (baseline only) | 8fbdb0ad: not completed (disk exhausted on a 2 vCPU / 7 GB host), died in 6 s with `couldn't create a temp dir: No space left on device`. Not run at 91094e5a |
| Benchmark build | `cargo bench --locked -p vb_core --bench aggregate_resource_budget --all-features --no-run`; `cargo bench --locked --workspace --no-run` | unverified | unverified | passing (one benchmark target) | | `bench-build-vb_core.log`, `bench-build-workspace.log`, `benchmark-policy.log` exist in the 8fbdb0ad directory but are 0 bytes | Not run: the run was stopped before these commands started. The empty files are not evidence |
| Benchmark regression policy | `cargo run --quiet --locked -p velvet-ballistics-workspace-tests --bin benchmark-policy --all-features -- --budget contracts/perf-budget.yaml --evidence evidence/benchmark-evidence.jsonl` | unverified | unverified | failed | | see above | Not run. A Rust implementation exists; `scripts/check-benchmark-regression-policy.py` is Python and was not run (Python excluded by owner) |
| Miri smoke | `bash scripts/run-miri-smoke.sh` then `bash scripts/check-miri-smoke-result.sh` | unverified | unverified | passing | | none | Not run (resource limit, see section 4) |
| LLVM coverage | Moon `coverage`: `cargo llvm-cov test -p vb_core --lib --all-features --lcov ...` (one test); release task `release-llvm-cov-workspace` | unverified | unverified | unverified | | none | `cargo-llvm-cov` not installed; not run |
| Sanitizers | Moon `sanitizer-address-check` (build only): `RUSTFLAGS="-Zsanitizer=address" cargo test -Zbuild-std --target x86_64-unknown-linux-gnu --workspace --all-features --no-run`; release task `release-sanitizer-executable` runs the tests for vb_runtime, vb_ipc, vb_storage and workspace_tests | unverified | unverified | unverified | | none | A sanitizer gate IS defined in the repo. Not run (resource limit) |
| Release build | `cargo build --locked --workspace --release` | unverified | unverified | unverified | | none | Not run |
| Hardened build | `cargo build --workspace --profile hardened` | unverified | unverified | unverified | | none | Not run |
| cargo audit / deny / vet | `cargo audit`, `cargo deny check`, `cargo vet` | unverified | unverified | unverified | | none | Tools not installed; not installed within the time budget |
| Mutation testing | Moon `mutants-smoke`, `verify-dst-mutants`, `release-mutants-vb-core`, `verify-queue-verus-mutants` | skipped | skipped | skipped | | none | `skipped (owner instruction)`. Definitions intact, see section 3a |
| Live Beads checks | Moon `remote-tracker`, `blocker-closure-evidence` | skipped | skipped | skipped | | none | `skipped (owner instruction)`. Definitions intact, see section 3a |
| DST default campaign (`verify-dst`) | `cargo dst ...` via `scripts/check-dst.sh` | passing | unverified | passing | | | Run by the lead, not by this review |
| `cargo dst release` | `cargo dst release` | unverified | unverified | passing | 4,096 runtime seeds, 64 workflow seeds, 189 distinct passing tests | `candidate/a49a5255/dst-release.log` | See section 8 |
| TLC models | `verify-dst-models` | passing (non-mutation parts) | passing (non-mutation parts) | passing (three runners; others unchanged since 91094e5a) | | | 91094e5a adds `StrictTimerRecovery` and rewrites four models in `specs/tla/` |
| Verus registry (`bash scripts/verify-verus.sh`) | `bash scripts/verify-verus.sh` | unverified | passing (reported by lead, Verus 0.2026.12.13.c2ee748, toolchain 1.100.1) | passing | exit 0, 38 passing targets | `proof-lead/verify-verus-91094e5a.log` (run by the lead, not by this review) | With Verus 0.2026.05.05.d03e906 three proofs do not compile. The repository does not pin a Verus version |
| Verus production binding | `bash scripts/check-verus-production-binding.sh` | unverified | passing (reported by lead, same Verus version) | passing | exit 0; STRONG 4 / WEAK 33 / VACUUM 0 | `proof-lead/verus-binding-91094e5a.log` (run by the lead) | Not run at 8fbdb0ad |

### Per-target counts for the compat workspace_tests run (identical at both revisions)

| Target | Passed | Failed | Ignored |
|---|---|---|---|
| fjall_keyspace_manifest_tests | 23 | 0 | 0 |
| legacy_wire_decoder | 5 | 0 | 0 |
| master_wire_contract | 1 | 0 | 0 |
| postcard_envelope_wire_tests | 23 | 0 | 0 |
| restate_decode_error_taxonomy_tests | 6 | 0 | 0 |
| restate_explicit_migration_skeleton_tests | 51 | 0 | 0 |
| restate_postcard_newtype_compat_tests | 39 | 0 | 0 |
| restate_storage_blackhat_fixture_corpus | 21 | 0 | 0 |
| run_admission_human_compat | 4 | 0 | 0 |
| vb_c4hzw_historical_replay | 1 | 0 | 0 |
| vb_c4hzw_legacy_admission | 3 | 0 | 0 |
| vb_eyij7_migration_regression | 33 | 0 | 0 |
| Total | 210 | 0 | 0 |

The test binaries for these targets carry the same build hashes at both revisions, which fits the fact that no production source changed. The per-revision status above is still based on the run at each revision.

Compat fixtures and tests identified but not run as separate targets: `crates/vb_storage/src/codec/tests/compat_parity.rs` and `timestamp_compat.rs` (included in the vb_storage lib filter by name only if they match `compat`/`wire`), and the fixture directories under `crates/vb_core/tests/fixtures`, `crates/vb_runtime/tests/fixtures`, `crates/velvet_ballistics/tests/fixtures`, `crates/workspace_tests/tests/fixtures` (including `legacy-wire`).

## 3. Safety lints and gate-definition checks

### Workspace safety lints (RELEASE_CHECKLIST.md section 3), `Cargo.toml` lines 61-84, identical at both revisions

```
[workspace.lints.rust]
unsafe_code = "forbid"
...
[workspace.lints.clippy]
unwrap_used = "forbid"
expect_used = "forbid"
panic = "forbid"
panic_in_result_fn = "forbid"
todo = "forbid"
unimplemented = "forbid"
dbg_macro = "forbid"
indexing_slicing = "deny"
string_slice = "forbid"
get_unwrap = "deny"
arithmetic_side_effects = "deny"
as_conversions = "deny"
let_underscore_must_use = "deny"
await_holding_lock = "deny"
```

All nine lints the checklist names are present with the required levels. Eleven crates inherit them (`[lints] workspace = true`). Exceptions: `fuzz/Cargo.toml` (a workspace member) sets its own lints with `unwrap_used`, `expect_used` and `panic` at `deny` rather than `forbid`; `crates/boundary_inventory` and `crates/reference` set only `unsafe_code = "forbid"` and are not workspace members.

### 3a. Skipped by owner instruction: mutation testing and live Beads

Both are `skipped (owner instruction)` and were not run. Gate definitions were checked for integrity:

- `git diff 8fbdb0ad -- <files>` was empty at 8fbdb0ad for `scripts/release-mutants.sh`, `scripts/check-queue-mutants.sh`, `scripts/check-crash-mutants.sh`, `scripts/check-queue-verus-mutants.sh`, `.moon/tasks/all.yml`, `.moon/tasks/release.yml`, `scripts/check-remote-tracker.sh`, `crates/workspace_tests/tests/tooling/remote_tracker.sh`, `scripts/check-vb-jpq7-closure-evidence.sh`.
- `git diff 8fbdb0ad 91094e5a -- scripts/release-mutants.sh scripts/check-queue-mutants.sh scripts/check-crash-mutants.sh scripts/check-queue-verus-mutants.sh scripts/check-remote-tracker.sh .moon/tasks/release.yml` is empty (zero lines).
- `.moon/tasks/all.yml` differs in three hunks only: (1) task `verify-dst`, `inputs` gains `timer_authority.txt` and `strict_timer_recovery.txt` fixtures; (2) task `verify-dst-models`, the runner loop gains `check-strict-timer-model check-runtime-models`; (3) task `verify-dst-models`, `inputs` gains `timer-graph.rs`, `check-strict-timer-model.sh`, `check-runtime-models.sh`, `specs/tla/*`, `strict-timer-oracle.rs` and the `strict_timer_recovery.txt` fixture. No mutation task (`mutants-smoke`, `verify-dst-mutants`, `verify-queue-verus-mutants`, `release-mutants-vb-core`) and no Beads task (`remote-tracker`, `blocker-closure-evidence`) changed.
- `.beads/metadata.json` and `.beads/config.yaml`, which the `remote-tracker` task lists as inputs, are not present in the tree.

## 4. Not run / unverified

| Item | Reason |
|---|---|
| Doc tests (91094e5a), benchmark build, benchmark regression policy, Miri smoke, LLVM coverage, sanitizers, release build, hardened build | Disk exhausted on a 2 vCPU / 7 GB host shared with other agents; the lead stopped further builds and will run these serially on the release candidate |
| Full workspace test totals and the ignored-test list | Same cause; see section 6 |
| `cargo audit`, `cargo deny check`, `cargo vet`, `cargo hack` (feature powerset, `--no-default-features`), `cargo nextest` (Moon `test` task uses it), `cargo llvm-cov`, `cargo fuzz` | Tools not installed; installing them competes with the same disk and CPU budget |
| `check-error-exhaustiveness.sh`, `check-doc-taint-consistency.sh` | Need a `cargo run` build of the workspace_tests crate, which did not complete |
| Kani, TLC, Verus (including `check-production-inner-drift.sh`, which needs `verus`) | Out of scope for this review; handled by another agent. Tools absent here |
| Fuzz campaign (`fuzz-smoke`, `fuzz-tsan`, `fuzz-regress`, `fuzz-proptest`) and the bounded libFuzzer `--all-targets` run described in RELEASE_CHECKLIST.md | Not run; `cargo-fuzz` not installed |
| DST campaigns, `cargo dst release`, power-loss testing | Run by the lead |
| Python scripts (`scripts/check-benchmark-regression-policy.py`, `check-workspace-assertions.py`, `check-test-determinism.py`, `audit-spec-citations.py` and others) | not run: Python excluded by owner |
| `cargo package`, `cargo doc --workspace --no-deps`, `moon ci` | Not run |

## 5. Earlier receipts and whether they apply

Findings across the whole tracked tree:

- Of 10,313 distinct 40-hex strings found in tracked files, 7 resolve to commits in this shallow repository (the 8fbdb0ad scan; the later e6c7e785 evidence adds an eighth). All are benchmark-run revisions. No file cites 8fbdb0ad or 91094e5a.
- A receipt's revision matching an ancestor does not make it evidence for this revision; all rows below are `unverified` for 8fbdb0ad and 91094e5a.

| Evidence file | Claimed gate | Revision cited | Applies to 8fbdb0ad / 91094e5a? |
|---|---|---|---|
| `evidence/benchmark-evidence.jsonl` (3 entries) | performance regression policy | `947c5f9d4604fa4a0de602b6e197795f5fd9c256`, baseline `adee33b0` (not in repo) | No / No. Ancestor, two commits before 8fbdb0ad and four before 91094e5a; 12 files under `crates/` differ between 947c5f9d and 8fbdb0ad (runtime timer/shard, storage recovery, tests) |
| `evidence/benchmark-evidence.jsonl` (3 added entries) | performance regression policy | `e6c7e7856d65ea6cfa9990d59921bbabd083c125` | Added by commits after 8fbdb0ad (not applicable to it). For 91094e5a: ancestor, two commits before; `crates/` differs from 91094e5a only in `dst/runner/worker.rs` (private DST runner), so the benchmarked code is the same, but the receipt is for another revision: `unverified` |
| `evidence/benchmark-runs/e6c7e7856d65-20261215T230100Z/provenance.json` and run files | same | commit `e6c7e7856d65ea6cfa9990d59921bbabd083c125`, baseline `adee33b0b5cd52169a1f4be632decb10fd611e1c` | Same as the row above |
| `evidence/benchmark-runs/{947c5f9d4604, e0718185040d, f405e7dc4656, c7d49213aee4, 4b994b446861, af68fcc54c3a, 8c320098e0c6}-20261215T…` | benchmarks | each named revision (all ancestors within `git log -40`) | No / No (older ancestors; 89 to 97 `crates/` files differ from 8fbdb0ad for the oldest) |
| `evidence/benchmark-runs/{a449c42a-session01/02, c32751de-session01, r86, r121, r131, r161, r163, r178}`, `evidence/benchmark-archives/*` | benchmarks | short hashes not resolvable | Unknown / Unknown |
| `docs/benchmark-evidence-2026-11-04.md`, `-11-06.md`, `-11-09.md` | benchmarks | `260ad7c4…`, `5b08302c…`, `ca9cb7e6` (not resolvable), dated 2026-11 | Unknown / Unknown (no docs/benchmark-evidence file was added or changed after 8fbdb0ad) |
| `docs/proof-coverage.md` | proof counts, Kani/Verus/TLC coverage | main `5dd3025e` and `c0151645`, dated 2026-11-13 (not resolvable) | Unknown / Unknown |
| `docs/performance-contract.md`, `docs/deterministic-simulation.md` | policy / procedure | no revision cited (the latter shows a command template that records `git rev-parse HEAD`) | No receipts contained |
| `evidence/proof-evidence.md` | Kani proof obligations | none; dated 2026-05-25; states "No raw logs in workspace; all claims UNVERIFIED" | No / No |
| `evidence/proof-writer-report.md`, `evidence/test-writer/*` | proof/test authoring | none; dated 2026-05 | No / No |
| `evidence/trusted-base-ledger.jsonl` (80 rows) | trusted base | none; no date | No / No |
| `reports/verification-ledger.jsonl` (28 rows), `reports/proof-test-source-alignment.jsonl` | Kani/proptest ledger | none; timestamps 2026-05-26 | No / No |
| `reports/formal-verification-report*.md`, `reports/kani-report.md`, `reports/proptest-report.md` | formal verification, Kani, proptest | none; dated 2026-05-25 | No / No |
| `reports/mutation/requirements.json` | mutation requirements | none; undated | No / No |
| `.beads/moon-ci-output.md`, `.beads/moon-ci-status.txt` | `moon ci` | "Head revision: HEAD"; "Resolved targets: 0"; empty `EXIT_CODE` | No / No. No task ran |
| `.beads/vb-2lyiw/evidence/main-publication-receipt-v1.json` | main publication | `fd1cde54357fbdf0d3a1757ad33907863e112f9e`, 2026-10-22 (not resolvable) | Unknown / Unknown |
| `.beads/qi37-*-landing-evidence.md`, `.beads/manual-qa-smoke.md`, `.beads/proof-review-rounds-1-3.md` | landing / QA / proof review | jj and git hashes, 2026-05; not resolvable | Unknown / Unknown |
| `.evidence/{qualify, reconciliation-r24, taxonomy60, unqualified-preservation-r30}` | qualification, reconciliation | hashes present (400+ checked), none resolvable; dates 2026-04 to 2026-11 | Unknown / Unknown |
| `evidence/{runtime-a2, runtime-a3, fuzz-wave25-closure-local}` | runtime and fuzz closure | dates 2025-11 to 2026-07; none of the few hashes resolve | Unknown / Unknown |
| Root `vb-c4hzw-*`, `vb-s4hfc-*`, `crash-*` | agent run logs, fuzz crash inputs | none; paths point to another host | No / No |

### Stray artifacts the checklist says must not ship

`bash scripts/prepare-public-release.sh --dry-run` (log `prepare-public-release-dry-run.log`) reports, as tracked bloat: `.beads/` (15,042 files, 499 MiB), `.evidence/` (822, 100 MiB), `evidence/` (4,177, 48 MiB), `to-fix/` (91), `local/` (2), `bd/` (11), `RULES-README.md`, an empty `restate` gitlink, 4 root `crash-*` files and 30 root `vb-*` files (723 KiB). Total 20,181 files, 81.77% of the 24,679 tracked files, at 8fbdb0ad. `AGENTS.md` and `config.yaml` are absent. At least 35 tracked files outside those paths contain `/home/lewis` or `/Users/` host paths; among README, CHANGELOG, SECURITY, CONTRIBUTING, examples/README.md, `Cargo.toml`, `.moon`, `scripts` and `crates`, only `scripts/prepare-public-release.sh` matched, and it appears to hold them as scrub patterns. Directories `.artifacts/`, `.omp/` and `.config/` are tracked too; the first two are not in the script's exclusion list and the checklist asks for review of whether such directories should be excluded.

## 6. Failures and classification

### forbidden-scan.sh (both revisions): tool failure

`script-forbidden-scan.log`, first lines:

```
bash scripts/forbidden-scan.sh
error[E0583]: file not found for module `command`
 --> scripts/forbidden_scan.rs:5:1
5 | mod command;
...(same for `patterns`, `scan`, `types`)
error: could not compile `vb-forbidden-scan-runner` (bin "vb-forbidden-scan-runner") due to 4 previous errors
exit=101
```

The script generates a runner crate that pulls `scripts/forbidden_scan.rs` in with `#[path]`; for a non-`mod.rs` file loaded that way, its child modules are resolved in `scripts/` rather than `scripts/forbidden_scan/`, where `command.rs`, `patterns.rs`, `scan.rs` and `types.rs` actually live. Deterministic, identical at both revisions, so not retried. Classification: tool failure (the gate script itself is broken). It is not a production defect. The gate is not referenced by RELEASE_CHECKLIST.md or the Moon tasks. The production-code scan is therefore not evidenced by this script.

### check-production-inner-drift.sh (both revisions): tool failure

```
timeout 1200 bash scripts/check-production-inner-drift.sh
DRIFT: native production build failed; see target/verus-drift/drift.log
...verus: command not found / Cannot determine the exact Verus Rust toolchain.
exit=1
```

The drift log shows `verus: command not found`. The script's native-build step calls `verus --version`, and Verus is not installed on this host. Classification: tool failure (missing tool), not a drift finding in the sources. At 8fbdb0ad the summary was 34 mirror files, 33 extern files scanned, 1 drift finding (the native build failure itself).

### Full workspace tests (both revisions) and doc tests (8fbdb0ad): infrastructure timeout/resource limit

`test-workspace-all-features.log` at 8fbdb0ad: after 369 s, `error: could not compile velvet-ballistics-workspace-tests (test "cancel_kill_lattice_tests")`, `No space left on device (os error 28)`, `linking with cc failed ... collect2: fatal error: ld terminated with signal 7 [Bus error]`, exit 101. At 91094e5a (`--no-fail-fast`, 257 s): linker `Bus error` for `vb_f1_owned_root_bundle` and `failed to write file ... incremental/...` for `retry_tracker_differential`, exit 101. No test binary ran, so no test failure is observed. `test-doc-workspace.log` at 8fbdb0ad: `couldn't create a temp dir: No space left on device`, exit 101 after 6 s. Classification: infrastructure timeout/resource limit. The root cause is a shared target directory that reached about 22 GB on a disk that also held other agents' build output. These gates are `not completed (disk exhausted on a 2 vCPU / 7 GB host)` and give no evidence either way.

## 7. Limitations

- Bounded verification, fixed seed counts and sampled test suites are not proof of correctness. A passing test run shows only that the tested cases passed.
- Results are for this machine (2 vCPU, 7 GB, shared) and the two named revisions only. They do not carry over to later revisions, other toolchains or other hosts.
- Passing static gates (fmt, clippy, check, script scans) say nothing about runtime behaviour. The most important runtime evidence, the full workspace test suite, did not complete.
- Receipts older than the pinned revisions are listed for transparency and are not counted as evidence.
- The repository is a shallow clone, so claims about revisions older than `28c15cfc` cannot be checked.
- The candidate column is empty. The lead will rerun the gates on the release candidate and extend the table.
- The Verus version is not pinned by the repository. Results differ by version: the two Verus rows record the version used by the lead; a different version may fail (three proofs do not compile with 0.2026.05.05.d03e906). Those rows are lead-reported and were not run by this review.

## 8. Candidate `a49a5255`

The lead ran these gates one at a time on `a49a525540e4aa8d8af7b0df6b4868d4bdddeb18`, which is main `91094e5a` plus the assurance commits. Logs are in `evidence/assurance-2026-12-15/candidate/a49a5255/`. Every cargo command ran with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Debug information was switched off because the full workspace test build exhausted the disk with it on. Debug assertions and overflow checks stay enabled in these profiles.

| Gate | Exact command | Status | Key numbers | Log |
|---|---|---|---|---|
| Formatting | `cargo fmt --all -- --check` | passing | exit 0 | `fmt.log` |
| Seven script gates | `bash scripts/check-{source-length,test-integrity,no-rustc-bootstrap,panic-surface,ignored-fallible-results,nightly-features,workspace-assertions}.sh` | passing | exit 0 each | `script-*.log` |
| Clippy, lib/bins/examples | `cargo clippy --locked --workspace --lib --bins --examples --all-features -- -D warnings` | passing | exit 0 | `clippy-lib-bins-examples.log` |
| Clippy, all targets | `cargo clippy --locked --workspace --all-targets -- -D warnings` | passing | exit 0 | `clippy-all-targets.log` |
| Full workspace tests | `cargo test --locked --workspace --all-features --no-fail-fast` | passing | 535 targets, 19,724 passed, 0 failed, 4 ignored | `test-workspace-all-features.log` |
| Doc tests | `cargo test --locked --doc --workspace` | passing | 9 passed, 0 failed | `test-doc.log` |
| Strict timer model | `bash scripts/check-strict-timer-model.sh` | passing | 70 generated, 33 distinct, fixture identical | `model-strict-timer.log` |
| Wait recovery model | `bash scripts/check-wait-recovery-model.sh` | passing | 75,675 generated, 13,390 distinct, 820 transitions, fixture identical | `model-wait-recovery.log` |
| Four runtime models | `bash scripts/check-runtime-models.sh` | passing | pinned counts match | `model-runtime-models.log` |
| Verus registry | `bash scripts/verify-verus.sh` | passing | 38 targets, 0 errors, Verus `0.2026.12.13.c2ee748` | `verus-registry.log` |
| Verus production binding | `bash scripts/check-verus-production-binding.sh "$PWD"` | passing | STRONG 4, WEAK 33, VACUUM 0 | `verus-production-binding.log` |
| DST default campaign | `cargo dst` | passing | 128 runtime seeds, 8 workflow seeds, 189 distinct passing tests; wait simulation 1,064/1,064 transitions, 11/11 fault classes, digest `a7f61b3abbccaee4` | `dst-check.log` |
| DST release campaign | `cargo dst release` | passing | 4,096 runtime seeds, 64 workflow seeds, 189 distinct passing tests; wait simulation 4,096 cases, 52,053 operations, 1,064/1,064 transitions, 11/11 fault classes, digest `fa78cc5a200a19b9`; 449 s | `dst-release.log` |
| Miri smoke | `bash scripts/run-miri-smoke.sh` | passing | 1 test, exit 0 | `miri-smoke.log` |
| Benchmark build | `cargo bench --locked -p vb_core --bench aggregate_resource_budget --all-features --no-run` | passing | exit 0; the workspace-wide benchmark build was not run | `bench-build.log` |
| Benchmark regression policy | `cargo run --quiet --locked -p velvet-ballistics-workspace-tests --bin benchmark-policy --all-features -- --budget contracts/perf-budget.yaml --evidence evidence/benchmark-evidence.jsonl` | failed | exit 1: evidence measured at `e6c7e785` is stale for the candidate | `benchmark-policy.log` |

The four ignored tests are `crash_child_marker`, `queue::writer::crash_dst::child_flush`, `queue::writer::crash_dst::replay_survives_second_crash` and `queue::writer::crash_dst::torn_tail::every_buffered_tail_prefix_recovers_whole_groups`. The first two are subprocess entry points. The simulation campaign runs the last two with `--ignored --exact`.

The crash, retry, reservation and timer model scripts interleave TLC with mutant runs, so they were not run as scripts on the candidate. Their non-mutation parts passed at `8fbdb0ad` and `91094e5a` (see `docs/proof-gaps.md`), and their specs, oracles and fixtures are unchanged since `91094e5a`.

A run at `180f14d1`, three commits before the candidate, found two tests that fail when the suite runs as root: `parse_decode_error_invalid_keyspace_path` and `journal_open_fails_for_missing_directory`. Both opened a journal under `/nonexistent`, which root can create. They are test defects, and the candidate changes each to use a path below a regular file. The log is `candidate/test-workspace-all-features.pre-180f14d1.log`. Its third failure was the model comparison test, which was stale at that commit and was updated in the next one.

The benchmark policy fails because it counts every file under `crates/vb_runtime/src` and `.moon/tasks/all.yml` as performance-relevant. The candidate adds test-only files there and one model runner to the Moon task. No production source changed since `91094e5a`. The gate needs the benchmarks measured again at the candidate on the benchmark host. This host is not suitable for that.

Not run on the candidate: `cargo check` (covered by Clippy and the test build), the compatibility targets as a separate command (they are part of the full workspace run), the workspace-wide benchmark build, LLVM coverage, sanitizers, release and hardened builds, supply-chain tools, Kani, fuzzing, mutation testing and the live Beads checks. Bounded model checking and seed counts are evidence for the stated bounds and seeds only.

## 9. Candidate `85944d25`

`85944d25bf8f3abef14110a8569863da2b715e96` is main `ba9cd90f` plus two recovery fixes in production code, the commit-boundary census and a Clippy fix in a runner test. The lead ran these gates one at a time with the same environment as section 8. Logs are in `evidence/assurance-2026-12-15/candidate/85944d25/`.

| Gate | Exact command | Status | Key numbers | Log |
|---|---|---|---|---|
| Formatting | `cargo fmt --all -- --check` | passing | exit 0 | `fmt.log` |
| Source length, test integrity | `bash scripts/check-source-length.sh`, `bash scripts/check-test-integrity.sh` | passing | exit 0 each | `script-*.log` |
| Clippy, lib/bins/examples | `cargo clippy --locked --workspace --lib --bins --examples --all-features -- -D warnings` | passing | exit 0 | `clippy-lib-bins-examples.log` |
| Clippy, all targets | `cargo clippy --locked --workspace --all-targets -- -D warnings` | passing | exit 0; failed at `ba9cd90f` and `fe69ec36` | `clippy-all-targets.log`, `../fe69ec36/clippy-all-targets.log` |
| Full workspace tests | `cargo test --locked --workspace --all-features --no-fail-fast` | passing at `fe69ec36` | 535 targets, 19,754 passed, 0 failed, 4 ignored | `../fe69ec36/test-workspace-all-features.log` |
| Runner unit tests | `cargo test --locked -p velvet-ballistics-workspace-tests --bin dst` | passing | 59 passed | `test-dst-runner.log` |
| Doc tests | `cargo test --locked --doc --workspace` | passing | 9 passed, 0 failed | `test-doc.log` |
| Strict timer model | `bash scripts/check-strict-timer-model.sh` | passing | fixture identical | `model-strict-timer.log` |
| Wait recovery model | `bash scripts/check-wait-recovery-model.sh` | passing | 75,675 generated, 13,390 distinct, 820 transitions | `model-wait-recovery.log` |
| Four runtime models | `bash scripts/check-runtime-models.sh` | passing | pinned counts match | `model-runtime-models.log` |
| Verus registry | `bash scripts/verify-verus.sh` | passing | 38 targets, 0 errors, Verus `0.2026.12.13.c2ee748` | `verus-registry.log` |
| Verus production binding | `bash scripts/check-verus-production-binding.sh "$PWD"` | passing | STRONG 4, WEAK 33, VACUUM 0 | `verus-production-binding.log` |
| Production-inner drift | `timeout 1200 bash scripts/check-production-inner-drift.sh` | passing | 0 drift findings | `verus-inner-drift.log` |
| Miri smoke | `bash scripts/run-miri-smoke.sh` | passing | 1 test | `miri-smoke.log` |
| DST default campaign | `cargo dst` | passing | 128 runtime seeds, 8 workflow seeds, 241 distinct passing tests; wait simulation digest `a7f61b3abbccaee4` | `dst-check.log` |
| DST release campaign | `cargo dst release` | passing | 4,096 runtime seeds, 64 workflow seeds, 241 distinct passing tests; wait simulation digest `fa78cc5a200a19b9`; 682 s | `dst-release.log` |

The full workspace run is from `fe69ec36`, the parent of `85944d25`. The two revisions differ only in `crates/workspace_tests/src/bin/dst/waitsim/tests.rs`, and the runner unit tests cover that file at `85944d25`.

`cargo clippy --locked --workspace --all-targets -- -D warnings` failed on main at `ba9cd90f`: a runner test used assertions in a function that returns `Result`. `85944d25` fixes it without weakening an assertion.

Not rerun on this candidate: benchmark build and benchmark policy. This candidate changes production recovery code, so the benchmarks must be measured again on the benchmark host. The crash, retry, reservation and timer model scripts, coverage, sanitizers, release and hardened builds, supply-chain tools, Kani and fuzzing were not run. Mutation testing and the live Beads checks stay skipped on the owner's instruction.

The census pins one open defect family, described in `docs/proof-gaps.md` section 12. A green run of this matrix does not mean that defect is absent. It means the defect is unchanged.

## 10. Candidate `c7e06d09`

`c7e06d09a2434816c3dfe72fc84a92c3f832f961` is main `e5d0a2af` plus one change: recovery keeps the executed-step count and the parallel limit (`docs/proof-gaps.md` section 12). The lead ran these gates one at a time with the same environment as section 8. Logs are in `evidence/assurance-2026-12-15/candidate/c7e06d09/`.

| Gate | Exact command | Status | Key numbers | Log |
|---|---|---|---|---|
| Formatting | `cargo fmt --all -- --check` | passing | exit 0 | `fmt.log` |
| Source length, test integrity | `bash scripts/check-source-length.sh`, `bash scripts/check-test-integrity.sh` | passing | exit 0 each | `script-*.log` |
| Clippy, lib/bins/examples | `cargo clippy --locked --workspace --lib --bins --examples --all-features -- -D warnings` | passing | exit 0 | `clippy-lib-bins-examples.log` |
| Clippy, all targets | `cargo clippy --locked --workspace --all-targets -- -D warnings` | passing | exit 0 | `clippy-all-targets.log` |
| Full workspace tests | `cargo test --locked --workspace --all-features --no-fail-fast` | passing | 535 result lines, 19,755 passed, 0 failed, 4 ignored; 847 s | `test-workspace-all-features.log` |
| Runner unit tests | `cargo test --locked -p velvet-ballistics-workspace-tests --bin dst` | passing | 59 passed | `test-dst-runner.log` |
| Doc tests | `cargo test --locked --doc --workspace` | passing | 9 passed, 0 failed | `test-doc.log` |
| Strict timer model | `bash scripts/check-strict-timer-model.sh` | passing | fixture identical | `model-strict-timer.log` |
| Wait recovery model | `bash scripts/check-wait-recovery-model.sh` | passing | 75,675 generated, 13,390 distinct | `model-wait-recovery.log` |
| Four runtime models | `bash scripts/check-runtime-models.sh` | passing | pinned counts match | `model-runtime-models.log` |
| Verus registry | `bash scripts/verify-verus.sh` | passing | 38 targets, 0 errors, Verus `0.2026.12.13.c2ee748` | `verus-registry.log` |
| Verus production binding | `bash scripts/check-verus-production-binding.sh "$PWD"` | passing | STRONG 4, WEAK 33, VACUUM 0 | `verus-production-binding.log` |
| Production-inner drift | `timeout 1200 bash scripts/check-production-inner-drift.sh` | passing | 0 drift findings | `verus-inner-drift.log` |
| Miri smoke | `bash scripts/run-miri-smoke.sh` | passing | 1 test | `miri-smoke.log` |
| DST default campaign | `cargo dst` | passing | 128 runtime seeds, 8 workflow seeds, 242 distinct passing tests; wait simulation digest `a7f61b3abbccaee4` | `dst-check.log` |
| DST release campaign | `cargo dst release` | passing | 4,096 runtime seeds, 64 workflow seeds, 242 distinct passing tests; wait simulation digest `fa78cc5a200a19b9`; 691 s | `dst-release.log` |

An earlier revision of this change, `ef5ec8c2`, failed the full workspace run: 8 tests in 2 targets. Six hand-built journals in `runtime_fjall_pending_action_recovery` carry an input as a slot row, which engine replay refuses; the summary path recovered them before. `c7e06d09` falls back to the summary path for any history that path recovered before. Two tests in `shipping_suspension_recovery` expected an executed count of 1 after recovery into a handler ask. The uninterrupted run has 2 there, and the tests now expect that. The failing log is `../test-workspace-all-features.pre-c7e06d09.log`.

No model or Verus target covers the changed code. The models stop at scalar-replay workflows, and the Verus results above only show that the existing proofs still verify. The evidence for this change is the census: twelve shapes, every commit boundary, real Fjall.

Not rerun on this candidate: benchmark build and benchmark policy. This candidate changes production recovery code, so the benchmarks must be measured again on the benchmark host. The crash, retry, reservation and timer model scripts, coverage, sanitizers, release and hardened builds, supply-chain tools, Kani and fuzzing were not run. Mutation testing and the live Beads checks stay skipped on the owner's instruction.

The census pins one open defect, described in `docs/proof-gaps.md` section 12: a summary-path plan cannot recover after a step succeeds downstream of an action. A green run of this matrix means that defect is unchanged. The executed count restored on the summary path is a lower bound when pure steps follow the last action ticket; no gate measures that case.
