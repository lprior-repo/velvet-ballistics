# Proof coverage

Use [the replay matrix](deterministic-simulation.md#which-states-run-against-the-implementation) for `cargo dst verify` and [the historical audit](proof-gaps.md) for assumptions and counterexamples. Record the exact revision, tool versions, checked bounds and logs. Counts of files or harnesses do not show which obligations ran.

| Run | Scope |
| --- | --- |
| `moon run :ci` | [Pipeline dependencies](../.moon/tasks/all.yml): DST, model and mutation checks, plus the [Kani baseline and heavy filters](../.moon/tasks/kani.yml) for `vb_core` and `vb_validate`. Check `.evidence/kani/baseline` for successful harnesses. |
| `moon run :verify-tlc` | [WorkflowBoundedAdmission and IdempotencySafety](../.moon/tasks/tlc.yml). Separate from the DST models. |
| `moon run :verify-verus` | [Registered targets](../contracts/proof_obligations.yaml). Every target compiles its production file and assumes no contract. [Production binding](../scripts/check-verus-production-binding.sh) also checks the callers. |
| `moon run :verify-verus-all` | [Workspace sweep](../.moon/tasks/verus.yml). Outside CI. |

When adding a transition, bind its production operation, refusal and ordered effects to executable model rows. Run the affected proof and replay, then remove a binding or change an effect to check that the gate fails for that reason.
