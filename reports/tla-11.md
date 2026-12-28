# Group 11: lanes, loops and step execution

Base `c2113cecf`. No production changes or production discrepancies found.
Of 149 assigned IDs, 133 have individual replay selectors, 11 are local-only
exclusions (value buffers, lane reads/progress, validation scratch, jitter and
isolated CLI input), and the five `measure (Claude)` rows retain their original
owners. Six longer selectors preserve pre-existing non-group claims because
census matching uses prefixes. Legacy public entry points are exercised directly,
not assumed to be called by deferred dispatch.

**Model and Rust boundary.** `scripts/check-runtime-models.sh --update-fixture`
and the normal check passed (86 models, 135 controls). TLC used the checked-in
same-name configs, one worker, seed/fingerprint 0, no new symmetry or state
constraints. Generated/distinct/depth:

* `FrameAccounting` 30/27/9: existing lane operations already cover setting the
  limit, admission and departure. `LaneAccounting` adds exact conservation and
  refusal checks. `DriveBudget` 72/60/5 already charges grants; replay composes
  them to exhaustion or Finish on a two-node workflow. Existing fair progress retained.
* `CollectRestore` 20/12/3: one two-item page via snapshot or journal, duplicate,
  wrong page, empty bytes and retirement. Retention, totals, refusal and weakly
  fair completion checked. `EmptyPage` 9/6/2: absent, early and terminal collector
  at public `collect_next`, not the unrelated `CollectFinish` edge.
* `CoreResume` 7/4/2: one suspended Do with no handler. Check publication and
  returned event on completion, failure and malformed length, not persistence.
  The last two models check safety with terminal stutter and no fairness claim.

**Negative controls.** Eleven targeted TLC mutants failed the intended properties.
In an isolated source copy, one fault at a time, the same named replay passed
without the fault and failed for each of the 133 functions. Faults included
skipped writes, false success, early exhaustion and spurious typed overflow.
Dropping the active lane jump initially survived because the outer join rewrites
pc. The added dispatch observation caught the identical deletion at pc 2 vs 5.
Six further mutants also failed: lose completion output (Clean vs Secret), skip
failure marking (Running vs Failed), double-charge a step (9996 vs 9998 left),
ignore finalization, bypass page matching, and keep terminal empty-page state.
Total: 139/139 individually activated production controls, not test substitutions.

**Measurement.** LLVM profiles at `566993b3e` confirm all 133 group pairs and
350 existing pairs. The mapper counted a bodyless `fn jump(...);` as a third
implementation. It now ignores such declarations, never hits on definitions:
removing either actual hit at `body_entry.rs:22,28` loses both credits.
`LC_ALL=C CENSUS_PACKAGES='vb_core vb_runtime' scripts/measure-census-coverage.sh`
passed (54 replays, 382 ledger pairs, including every group pair). Default
`--write` did not complete: the production CLI rejects `--list` after 73 of
77 replays. Four unrelated workspace tests are outside its package list.
Only mapped, observed pairs from the profiles were retained.

**Acceptance.** Rebuilt DST shipping dispatch, Verus (December 6, 100/86),
production drift, Flux, fmt and clippy passed.
Full locked all-feature workspace at `6f9ee7ca1` with four threads and tmpfs
journals exited 0: 19,613 passed, 0 failed, 4 ignored.
