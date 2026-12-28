# Handoff, 28 December 2026

The goal: every state change is a TLA+ action that is replayed on the real code, and every decision is a small pure function with a proof. A model, proof or gate counts only when a planted bug makes it fail.

## Where main stands

The commit that adds this file. It holds Claude's last batch and the slice 5 work of Lewis's agents.

- Tests: 541 programs, 19,719 passed, 1 failed in the last full run. The one was a checksum that asks for a review when replay code changes; it is reviewed, updated and passes. The recorded answers of recovery did not change.
- The top folders `fixtures`, `evidence`, `schemas`, `.beads` and others were deleted on main in the evening. One test read `fixtures/vb_5xs4_sources`, so the workspace tests no longer compiled. Its files now lie next to the test. After that the crates that could use those folders ran again: 398 programs, none failed.
- All 201 Verus proofs verify, and all 187 pinned uses of proved functions match production.
- All TLA+ models pass with their planted bugs, and so does Flux.
- Clippy and the source gates pass, except the ones named below.

What the last batch did is in the [changelog](../../CHANGELOG.md) under "Unreleased". Read its three upgrade warnings (older builds, loop costs, history limit) before a deployment.

| Problems from the audit | All | Done | Partly done | Open |
|---|---|---|---|---|
| Blocker | 13 | 13 | 0 | 0 |
| Serious | 97 | 68 | 18 | 11 |
| Minor | 112 | 19 | 25 | 68 |
| Suspected, not proved | 36 | 2 | 2 | 32 |

The work list `velvet-ballistics-work-list.xlsx` has every item with place, fix and proof needed.

## What to do next, in this order

1. **The four decisions**: [decisions-to-build.md](decisions-to-build.md). Free, nothing written.
2. **Checkpoint, steps 4 to 8**: a paused run is stored and a restart replays only what came after. Steps 1 to 3 are on main and switched off: no production code calls them. Read [the design](checkpoint-design.md), [the build plan](checkpoint-build-plan.md), [the state](checkpoint-state.md) and [the review](checkpoint-review.md). **Fix F1 and F2 of the review before step 4**: with F1 an image can resume a run that a full replay refuses, with F2 the image of another tenant is accepted.
3. **Kani, the rest of slice 1b** (Lewis's Kani agent, branch `slice/kani-all`). The other parts of slice 5 are on main: TLA+ groups 07 to 17 and Verus groups C to G. Nobody but their authors has reviewed them yet, so an independent review is worth its time, above all for the parts that moved production code into kernels.
4. **Slice 6**: [slice-6-rest.md](slice-6-rest.md) with [its list](slice-6-items.tsv). 73 smaller problems in the command line, the compiler, clean-up, tools and security. Five agents can work at once.
5. **Verus group A, recovery**: 172 decisions of the older list. The checkpoint work rewrote much of this code and proved ten of its decisions, so sort the list again first. Do it after step 6 of the checkpoint.
6. **Verus group B, shard**: 77 of 149 closed. Eight real decisions are left: `handle_missing_budget`, `open_gate_for`, `has_live_suspension`, `validate_run_exists`, `require_unfenced`, `prepare_awaiting_schedule`, `record_timer_ask_boundary`, and the restore in `recovery_store`.
7. **Coverage of the census**: several hundred functions in `census.tsv` are `unmeasured`. They have a model and a replay, but nobody has measured that the replay enters them. Run `scripts/measure-census-coverage.sh --write` on a machine with 30 GB free.

## What is stuck or red

- `check-source-length.sh` is red: about 30 functions over 25 lines and 25 files over 300. Nobody owns this. Its list of exceptions, `.config/source-length-exceptions.txt`, was deleted as well. Split them when no other branch touches the same files.
- `check-test-integrity.sh --base <old main>` names changed tests that have no approval row. The reviews judged them; the rows are tied to one base commit and end with it.
- No hosted workflow runs any check. Everything was run by hand on a machine with two processors. The `ci` task of moon was never run as a whole.
- A journal of an older build that ends exactly between a failed action and its handler is still set aside. New journals cannot end there.
- When a run is failed because its history is full, neither the server nor the socket prints the reason yet.
- Not run on this commit: the planted bugs for the proof callers as a whole (`check-queue-verus-mutants.sh`; the authors tried theirs one by one), `cargo dst check`, the fuzz targets beyond their saved inputs, Kani, the crash mutants, and the coverage measurement.

## How to check a change

| What | Command | Time on two processors |
|---|---|---|
| All tests | `cargo test --locked --workspace --all-features --no-fail-fast`, then `fuzz/` | about 60 min |
| Lint | `cargo clippy --locked --workspace --exclude velvet-ballistics-workspace-tests --lib --bins --all-features -- -D warnings` | 5 min |
| Simulation | `cargo dst check` | 30 min |
| Verus proofs and pinned callers | `scripts/check-verus-production-binding.sh` | 15 min |
| Planted bugs in proofs | `scripts/check-queue-verus-mutants.sh` | 3 h |
| TLA+ models and planted bugs | `scripts/check-runtime-models.sh`, `scripts/check-control-inventory-model.sh` | 20 min |
| Flux | `scripts/check-flux-guards.sh` | 5 min |
| Source gates | `scripts/check-panic-surface.sh`, `check-orphan-sources.sh`, `check-ignored-fallible-results.sh`, `check-hot-cold-forbidden-apis.sh`, `check-workspace-assertions.sh` | 5 min |

After a change of shard, engine or recovery code, four generated files must follow: `dst handler-graph`, `engine-graph`, `decoder-graph` and `census`. Write the output to a temporary file first; `dst` prints nothing when it refuses. A changed caller of a proved function must be copied into `verification/verus/callers/` after a review.

Do not merge into a folder in which one of the long scripts is running: bash reads a script while it runs.

## Rules that kept this honest

- An agent that did not write the code reviews every batch before it lands. In this batch a review found that a run near the row limit stopped every server start; all tests had passed.
- No force-push, tags or releases. No weakened test. No stored format change without a decision.
- A report names what was not run.
