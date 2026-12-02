# Plan: Refresh Measured Interpreter Benchmark Evidence for Shipping Main

**Repository:** lprior-repo/velvet-ballistics
**Bead:** vb-eirmk.75.5
**Author:** Lewis Prior

## Goal

Re-measure the three registered interpreter benchmark metrics with source-bound baseline and candidate binaries built at the current main commit, collect real sample/counter/allocation logs and metadata, and update the benchmark evidence file. The 3/5/3 percent regression thresholds in `contracts/perf-budget.yaml` remain unchanged. Old measurement files are preserved in archives; they are not retagged. The canonical benchmark policy gate (`moon run :benchmark-regression-policy`) must pass, and the refresh must receive independent review before shipping to main.

**Done means:** `evidence/benchmark-evidence.jsonl` contains three fresh measurement rows at the current HEAD commit; `moon run :benchmark-regression-policy` exits 0 with a `BenchmarkRegressionPolicyOk` message; all three metrics are within their 3/5/3 percent thresholds; the raw logs, sample JSON, and estimates JSON for every round are stored under `evidence/benchmark-runs/`; the refresh passes peer code review.

## Scope

### In Scope
- Build benchmark binaries (baseline and candidate) at the current main commit
- Run the 3 registered benchmarks with Criterion (6 rounds per side, alternating order, core pinning)
- Collect latency, instruction count, and allocation data for each metric
- Write new `evidence/benchmark-evidence.jsonl` with complete metadata for all three metrics
- Preserve the raw run artifacts (Criterion logs, sample/estimates JSON, perf instruction counts, heaptrack output, mpstat snapshots) under `evidence/benchmark-runs/<current-commit>-session01/`
- Run and verify `moon run :benchmark-regression-policy` passes
- Open a pull request against main for review

### Out of Scope
- Changing the 3/5/3 percent thresholds in `contracts/perf-budget.yaml`
- Retagging or rewriting old benchmark evidence
- Editing the benchmark policy validation code
- Adding or removing registered metrics
- Optimizing benchmarked code paths
- Changing the A/B testing protocol (still interleaved, 6 rounds, same metrics)

## EARS Requirements

1. **When** a main-merge candidate commit is measured, **then** the benchmark evidence must cite that exact commit as the source of the measured binaries.
2. **When** the benchmark policy gate is evaluated, **then** it must reject evidence rows whose source commit is not an ancestor of current HEAD.
3. **When** the benchmark policy gate is evaluated, **then** it must reject evidence rows when any performance-relevant file differs between the measured commit and the working tree.
4. **For each** registered metric in the perf-budget, **then** exactly one evidence row must exist, no duplicates, no omissions.
5. **When** a metric's candidate result exceeds its threshold_percent, **then** the gate must fail with the metric name and measured delta.
6. **When** an evidence row is missing any required metadata field, **then** the gate must fail with the field name and line number.
7. **When** an evidence row contains a forbidden marker string (e.g. `instructions=not-collected`), **then** the gate must fail.
8. **When** the gate passes, **then** it must output `BenchmarkRegressionPolicyOk` with the budget path, evidence path, and claim count.
9. **When** a benchmark run's raw log file is referenced but does not exist on disk, **then** the gate must fail.
10. **When** the input fixture changes, **then** the evidence must record the new fixture digest and the measurement must be repeated.

## Contract

### Preconditions
- Current commit is on `main` or a Factory session branch tracking `main`
- Three metrics are registered in `contracts/perf-budget.yaml` with thresholds
- Benchmark source code (`crates/workspace_tests/benches/velvet_ballistics.rs`) compiles
- Criterion 0.8.2, perf, and heaptrack are available on the host
- No untracked files exist under performance-relevant paths

### Postconditions
- `evidence/benchmark-evidence.jsonl` exists with exactly three rows
- Each row has all 31 required fields
- Each row cites the current commit SHA (full 40-char)
- `moon run :benchmark-regression-policy` exits 0
- All three metrics are within their regression thresholds
- Raw run artifacts are stored under `evidence/benchmark-runs/<commit>-session01/`

### Invariants
- One evidence row per registered metric (bijection between budget metrics and evidence rows)
- `baseline_value <= result_value` for all measurements (no speedups)
- `result_value <= baseline_value * (1 + threshold/100)` for all measurements
- All three metrics measured in the same session (same hardware, same binaries)
- Evidence commit is an ancestor of (or equal to) HEAD at gate evaluation time

### Error Cases
- Commit resolution fails (evidence cites a non-existent or non-ancestor commit)
- Perf-relevant file changed between measurement and gate evaluation (evidence is stale)
- Untracked file under a perf-relevant root (working tree not reproducible)
- Metric result exceeds threshold (regression detected)
- Missing required field in evidence row
- Referenced raw log file does not exist
- Duplicate metric in evidence file
- Forbidden placeholder string in evidence

## Phases

### Phase 1: Environment Preparation and Binary Build
**Goal:** Prepare the benchmark environment and build both baseline and candidate binaries at the current HEAD.

**Steps:**
1. Confirm the current HEAD commit SHA (full 40-char) and record it as `MEASURED_COMMIT`.
2. Install/confirm: Criterion 0.8.2 (via cargo bench), `perf`, `heaptrack 1.5.0`, `mpstat`, `taskset`, `sha256sum`.
3. Build the benchmark binary at the current HEAD with the `bench` profile:
   ```bash
   rustup run nightly-2026-04-28 cargo build --release -p velvet-ballistics-workspace-tests --benches --all-features
   ```
4. Record the binary's SHA-256 hash for the session metadata.
5. Determine the idle core for `taskset` pinning using `mpstat -P ALL 1 5` over 5 seconds.

**Acceptance Criteria:**
- Benchmark binary compiles without warnings
- Binary SHA-256 recorded
- Idle core identified (SMT siblings all idle at measurement time)
- All required tools verified (perf --version, heaptrack --version)

**Verification Command:**
```bash
sha256sum target/release/deps/velvet_ballistics-*
which perf heaptrack mpstat taskset
perf --version
heaptrack --version
```

### Phase 2: Benchmark Execution for All Three Metrics
**Goal:** Run all three registered metrics using the established A/B interleaved protocol, collecting Criterion sample means and process counters.

**Steps:**
1. Execute the benchmark suite with the established protocol:
   - 6 interleaved rounds per side (A/B alternating order per round)
   - Each run pinned with `taskset` to the idle core
   - Criterion args: `--noplot --sample-size 100 --warm-up-time 3 --measurement-time 5`
   - Metrics: `bench_engine_step_once_save_const_single_transition`, `engine_run_until_blocked_budget_10_small_workflow`, `ipc_frame_decode`
2. For each run, copy the Criterion `sample.json` and `estimates.json` to persistent storage under `evidence/benchmark-runs/<MEASURED_COMMIT>-session01/`.
3. Run `perf stat -e instructions:u` on the candidate binary once per metric for instruction count data.
4. Run `heaptrack` on the candidate binary once per metric for allocation data.
5. Log `mpstat` snapshots per run for CPU pinning evidence.

**Acceptance Criteria:**
- All three metrics measured 6 rounds each
- No run exceeds a 60-minute timeout (30 min per metric)
- Criterion produces estimates.json and sample.json for every run
- perf and heaptrack counters collected for each metric
- Raw Criterion log text captured for each run

**Verification Command:**
```bash
# Verify all expected artifacts exist
ls evidence/benchmark-runs/<MEASURED_COMMIT>-session01/runs/bench_engine_step_once_save_const_single_transition/ | wc -l
ls evidence/benchmark-runs/<MEASURED_COMMIT>-session01/runs/engine_run_until_blocked_budget_10_small_workflow/ | wc -l
ls evidence/benchmark-runs/<MEASURED_COMMIT>-session01/runs/ipc_frame_decode/ | wc -l
# Should be >=12 files per metric (6 A runs + 6 B runs)
```

### Phase 3: Evidence Computation and Writing
**Goal:** Compute baseline/result values and percent delta from Criterion sample means, then write the three evidence rows to `evidence/benchmark-evidence.jsonl`.

**Steps:**
1. For each metric, extract the Criterion mean estimate from each run's `estimates.json`.
2. Compute `baseline_value` = mean of 6 A-side Criterion means (in nanoseconds).
3. Compute `result_value` = mean of 6 B-side Criterion means (in nanoseconds).
4. Compute percent delta = `((result - baseline) / baseline) * 100`.
5. Verify delta <= threshold for each metric (3%, 3%, 5% respectively).
6. Extract latency percentile estimates from Criterion's `estimates.json` (p50, p95, p99).
7. Extract perf instruction count and heaptrack allocation count for each metric.
8. Compute SHA-256 of the input fixture file used.
9. Write three evidence rows to `evidence/benchmark-evidence.jsonl`, each containing all 31 required fields with actual measured values (no placeholders).
10. Verify the evidence file is valid JSONL with exactly 3 lines.

**Acceptance Criteria:**
- All three deltas within thresholds
- `evidence/benchmark-evidence.jsonl` has exactly 3 lines
- Each line is valid JSON with all required fields
- No forbidden marker strings present
- Raw log paths in evidence point to files that exist on disk

**Verification Command:**
```bash
wc -l evidence/benchmark-evidence.jsonl
python3 -c "
import json
with open('evidence/benchmark-evidence.jsonl') as f:
    lines = [l for l in f if l.strip()]
print(f'lines: {len(lines)}')
for i, l in enumerate(lines):
    row = json.loads(l)
    assert row['commit'] == '<MEASURED_COMMIT>', f'wrong commit on line {i}'
    print(f'{row[\"metric\"]}: {row[\"baseline_value\"]:.3f} -> {row[\"result_value\"]:.3f} ({row[\"claim\"]})')
"
```

### Phase 4: Policy Gate Verification
**Goal:** Run the canonical benchmark policy gate and confirm it passes.

**Steps:**
1. Run `moon run :benchmark-regression-policy` from the repository root.
2. Verify exit code is 0.
3. Verify output contains `BenchmarkRegressionPolicyOk budget=contracts/perf-budget.yaml evidence=evidence/benchmark-evidence.jsonl claims=3`.
4. If the gate fails, diagnose the issue (stale commit, missing field, threshold exceeded, etc.) and correct the evidence file.

**Acceptance Criteria:**
- Gate exits with code 0
- Output matches the expected `BenchmarkRegressionPolicyOk` format
- Claim count is 3

**Verification Command:**
```bash
moon run :benchmark-regression-policy
echo "exit: $?"
```

### Phase 5: Commit, Push, and Pull Request
**Goal:** Commit the refreshed evidence, push the branch, and open a pull request for independent review.

**Steps:**
1. Stage the updated evidence file:
   ```bash
   git add evidence/benchmark-evidence.jsonl
   ```
2. Commit with a descriptive message:
   ```bash
   git commit -m "bench: refresh measured interpreter benchmark evidence

Re-measured three registered metrics (bench_engine_step_once_save_const_
single_transition, engine_run_until_blocked_budget_10_small_workflow,
ipc_frame_decode) at current HEAD with source-bound binaries. All
three metrics within their 3/5/3% regression thresholds. Raw run
artifacts stored under evidence/benchmark-runs/<commit>-session01/."
   ```
3. Push the branch to origin.
4. Open a pull request against main using `source_control_create_change_request`.
5. Wait for peer review before merging.

**Acceptance Criteria:**
- Commit message references the measured commit and thresholds
- PR opens successfully against main
- PR description includes the delta for each metric

**Verification Command:**
```bash
git push origin factory/item-a6a16ef0-a90b-404e-b595-59ca741fbb75
```

## Test Plan

### Unit Tests
- Benchmark policy validation code: `moon run :test` runs all tests in `crates/workspace_tests/` including `benchmark_policy_tests.rs` and `benchmark_freshness_tests.rs`.

### Given/When/Then Scenarios
1. **Given** fresh evidence measured at the current HEAD **When** the policy gate is evaluated **Then** it passes and reports 3 claims.
2. **Given** evidence at an older commit **When** the policy gate is evaluated **Then** it rejects the evidence as stale.
3. **Given** a metric exceeds its threshold **When** the policy gate is evaluated **Then** it fails with the metric name and measured delta.
4. **Given** missing required metadata fields **When** the policy gate is evaluated **Then** it fails with the missing field name.

### Property Tests (proptest)
- No proptest invariants for the benchmark policy check (it is a procedural gate, not a pure function).

### Mutation Tests
- No mutation tests for the benchmark evidence refresh (evidence is measurement data, not executable code).

### Acceptance Criteria Mappings
| Phase | Task | Mapped Test/Command |
|-------|------|---------------------|
| 1 | Binary build | `cargo build --release -p velvet-ballistics-workspace-tests --benches --all-features` |
| 2 | Benchmark execution | Criterion completes with valid output files |
| 3 | Evidence computation | Python validation script verifies 3 valid JSONL lines with all required fields |
| 4 | Policy gate | `moon run :benchmark-regression-policy` exits 0 |
| 5 | PR open | `source_control_create_change_request` succeeds |

## Risks

### Risk: Hardware/thermal noise causes transient regression
**Mitigation:** Run 6 interleaved rounds per side; the Criterion mean over 6 runs should be stable. If the first session shows a threshold exceedance, run a second session before concluding.
**Check to catch early:** Delta values close to threshold (within 0.5% of limit) trigger an automatic second session.

### Risk: Commit moves during benchmark execution
**Mitigation:** Benchmark execution is ~15 minutes; unlikely to see a new commit. Verify HEAD unchanged before and after.
**Check to catch early:** `git rev-parse HEAD` before and after Phase 2.

### Risk: Criterion version or toolchain upgrade changes baseline
**Mitigation:** Use the same nightly-2026-04-28 toolchain and Criterion 0.8.2 as the previous measurement.
**Check to catch early:** Verify toolchain version with `rustc --version` and Criterion version from its output.

### Risk: Untracked file under perf-relevant root invalidates gate
**Mitigation:** Before running benchmarks, ensure the working tree has no untracked files under `PERF_RELEVANT_PATHS`.
**Check to catch early:** `git status --porcelain` before Phase 4.

## Assumptions

- The `main` branch is stable enough that the three metrics will remain within their 3/5/3% thresholds after the recent changes.
- Criterion 0.8.2 and nightly-2026-04-28 remain available in the host environment.
- No breaking changes have been made to the benchmarked code paths since the last measurement (a449c42a).
- The current commit (c32751de) will be an ancestor of (or equal to) the main HEAD when the pull request is opened.
- Peer review can be obtained within the same Factory run session.
