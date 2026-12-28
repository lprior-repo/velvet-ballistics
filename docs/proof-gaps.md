# Proof gaps and regression evidence

For current bounds and commands, use the [replay matrix](deterministic-simulation.md#which-states-run-against-the-implementation). The [2026-12-15 logs](../evidence/assurance-2026-12-15/README.md) describe earlier revisions, not the current release.

## Reading the evidence

- `proof/01–22`: `8fbdb0ad`. The rebase to `91094e5a` changed only `scripts/timer-oracle.rs` among those inputs; see log 42 for its rerun. Logs 30–32, 40–43 and `proof-lead/` used `91094e5a`.
- Verus `0.2026.05.05.d03e906` could not compile queue, reservation and timer proofs. `0.2026.12.13.c2ee748` verified 38 targets on `91094e5a`. Those targets included 25 proofs about hand-written copies with assumed contracts. They have been removed; see the next section. The [registry](../contracts/proof_obligations.yaml) now lists only proofs that compile the production file.
- TLC covers the configured graph. Fixture replay checks only exported observations. A Rust regression is not a refinement proof. Record the exact toolchain and revision with new evidence.

## What Verus does and does not prove

`scripts/check-production-inner-drift.sh` refuses copies and assumed contracts. `scripts/check-verus-production-binding.sh` runs every proof. For a kernel in its own file it also compares each production function that uses the kernel with `verification/verus/callers/<proof>.rs`, and refuses any other use. When a caller changes on purpose, review the change and copy the new function into that file. `scripts/check-queue-verus-mutants.sh` shows that a wrong kernel body and a wrong use are both refused.

A pin fixes the text of the caller. It does not prove that the caller computes the inputs correctly. Counting, map lookups, digest comparison and reading journal rows stay outside the proofs.

A kernel is small on purpose, so a proof covers a decision and not the code around it. On 28 December 2026 there are 100 proofs that compile the production body, and for 86 of them every production use is pinned. `verification/flux/guards.rs` also refines 23 functions that compare or choose numbers.

These claims were registered as proved and rested on copies or on contracts that contradicted the code. Nothing proves them now:

| Former claim | What remains |
| --- | --- |
| Workflow budget composition, bounds and recomputation | Tests. Single additions are proved in `shard_reservations.rs`, the slot and run-time limits in `budget_finalize.rs`. |
| `CompiledWorkflow::try_from_parts` validation | Tests and Kani harnesses that no gate runs. |
| Collect and v1 primitive lowering | Tests in `vb_compile`. |
| Run frame reset and snapshots | Tests. Dimensions are proved in `run_frame_invariant.rs`, step marks in `frame_marks.rs`. |
| Accepted-artifact envelope, decision table and atomic admission | Tests. Digest, certificate and capability decisions are proved in `capability_artifact_model.rs`. |
| `append_strict` after a failed commit | Crash replays. The assumed contract inserted a key that the copied body did not insert. |
| Digest checks at recovery and the recovery summary | Tests. The refusal order is proved in `recovery_verification.rs`. |
| `execute_do` outcome kinds, CLI exit codes | Tests. |

## What the census says

`census.tsv` has four classes. `bound` names a model and a replay. `uncovered` changes state and has no replay of a model that describes it. `unmeasured` names a model and a replay, but nobody has measured which of its functions the replay runs, so it counts as uncovered. `excluded` changes no run state. Inside a bound row, only the functions in `census_executed.tsv` count as covered. That ledger was measured at `68f2b6d63`. `cargo dst census-counts` prints the totals. On 27 December 2026 they were 352 covered, 1087 uncovered (130 of them unmeasured) and 478 excluded. `scripts/measure-census-coverage.sh` measures again and fails on an entry that its replay does not run.

The ledger shows that a function ran. It does not show that the model describes that function: every function of a model still shares one action from `transition_actions.tsv`. The scanner finds `&mut`, locks, atomics, commits, sends and writes to a field of `&self`. A wrapper that only calls such a function is not listed.

## Assumptions that matter

- Fjall commit atomicity, persistence across restart, clock behavior and transport delivery are external contracts. Queue selection does not prove staging, flush order or torn-tail recovery. Test the real adapters.
- Timer generation equality depends on the next journal sequence, the schedule's batch offset and the restored schedule sequence. Volatile timers need a retired-generation floor even after run ID reuse.
- `StrictTimerRecovery` assumes finite faults, fixed time and fair service. `WaitRecovery` also assumes eventual restart of blocked runs. After a refused continuation, an idle tick cannot resume the run. Reopen may append the next batch. At journal lengths 9, 10, 12, 13 and 16 the expected `(pc, executed)` pairs are `(1,2)`, `(2,2)`, `(2,3)`, `(3,3)` and `(3,4)`.
- The two-arm wait bound excludes 90 reference-model transitions and ten states requiring a third arm. A single workflow cannot establish all cold-recovery paths. Check scheduler, migration, reactor, quota and action coverage independently.

## 11. Incomplete success at the recovered program counter

At `55bb5a4fa`, recovery at a seven-row `StepSucceeded` prefix restarted the step and failed. A one-step tick budget can produce that prefix. Check `strict_restart_matrix_replays_ambiguous_one_step_budget_cut` and both `bound_gate_approval_continues_after_last_success` cases. Earlier cuts after `StepStarted` or `SlotWritten` must fail durably without a second start.

Replay must verify the compiled successor, retained input digest and taints. Gate and resume records are not control-flow edges. Refuse an unproven successor rather than re-executing an already completed step.

## 12. Recovery defects found by the commit-boundary census

`commit_boundary_census` exercises real Fjall cuts. Historical failures and the contracts to preserve:

| Failure | Required evidence |
| --- | --- |
| Completed action, answered timed ask or resolved wait revived after reopen (`dd6ba1a5`) | Restore the proven continuation, not the old suspension. Compare the whole journal and recovered frame. |
| Retry reused a fencing token (`dd6ba1a5`) | Restore the counter from the failed ticket before issuing the next attempt. |
| Summary lost executed steps, parallel limit and sequence (`e5d0a2af`) | Reconcile each charge with admission and history. Charge waits and asks on entry, not resolution. Reject unsupported accounting with `execution_accounting_unproven`. |
| Handler/action/ask stopped at length 15 (`d8b44c37b`) | Validate the original dispatch, completion value and taint. A later slot write cannot substitute for the receipt. Check `commit_boundary_census_handler_receipts_are_verified` and the delayed retry variant. |

These cases do not establish recovery for arbitrary nested or parallel workflows. Never infer authority solely from success counts, a matching step or a checkpoint supplied by the caller.
