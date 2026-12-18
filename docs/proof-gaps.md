# Proof gaps and regression evidence

For current bounds and commands, use the [replay matrix](deterministic-simulation.md#which-states-run-against-the-implementation). The [2026-12-15 logs](../evidence/assurance-2026-12-15/README.md) describe earlier revisions, not the current release.

## Reading the evidence

- `proof/01–22`: `8fbdb0ad`. The rebase to `91094e5a` changed only `scripts/timer-oracle.rs` among those inputs; see log 42 for its rerun. Logs 30–32, 40–43 and `proof-lead/` used `91094e5a`.
- Verus `0.2026.05.05.d03e906` could not compile queue, reservation and timer proofs. `0.2026.12.13.c2ee748` verified 38 targets on `91094e5a`. Passing a target with `assume_specification` does not verify the production body. Check the [registry](../contracts/proof_obligations.yaml) and the separate binding audit.
- TLC covers the configured graph. Fixture replay checks only exported observations. A Rust regression is not a refinement proof. Record the exact toolchain and revision with new evidence.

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
