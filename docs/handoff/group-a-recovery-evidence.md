# Group A: admission evidence and replay endings

| Obligation | Production decisions verified by Verus | Pinned production functions |
|---|---|---|
| PO-VERUS-180 | `evidence::current`, `evidence::policy` | `validate_current_admission`, `validate_recovered_policy_digest`, `validate_recovered_policy_pin`, and the ordering in `validate_recovered_admission_evidence` |
| PO-VERUS-181 | `ending::eligible` | `is_terminal_event`, `extract_terminal` |

`admissible` composes the evidence checks over projected inputs. It does not verify digest computation, comparisons, identity, capabilities or budget adequacy. Missing budget precedes missing input, then missing pin. Missing and mismatched pins remain distinct refusals. An unavailable recomputation and a digest mismatch both refuse recovery.

`latest` proves reverse selection on arbitrary slices of projected terminal flags and optional attempts for a supplied current attempt. Production uses `rev().find` with the same predicate. The iterator, `run_attempt`, event classification and extraction of the attempt are not formally proved by this result. The pins check source correspondence, not equivalence of the Rust iterator to the proof loop.

Focused regressions: `admission_evidence_precedence`, `policy_evidence_distinguishes_absence_and_disagreement`, `terminal_selection_uses_latest_matching_row_not_latest_ending`. The mutant gate plants missing input, policy mismatch and stale ending bugs in the kernels, plus incorrect budget, digest, pin and search direction in the callers. No other Group A decision is claimed here.

## Scalar driver row barriers

- PO-VERUS-182: `row_sequence::follows` requires the same run and an exact successor when a previous row exists. `advance` proves the position stays unchanged on rejection, including overflow. The sequence guard alone allows any first number. Admission header checks separately require zero.
- PO-VERUS-183: `prefix_barrier::after_row` and `scan` prove that once a non-header row arrives no future header can reopen the prefix. Classification of the six header variants remains in the pinned caller.

The pins cover `Driver::validate_sequence`, `Driver::close_admission_prefix` and their order in `apply_row`, reached through `apply_bound_event` and `apply_settled_event`. The proofs do not establish that dispatch succeeds or rolls back a row. In particular, a late origin passes the sequence check but fails at dispatch. `barrier_tests` exercises this distinction, wrong-run, duplicate and gap refusal before closure, and the last possible successor. No census coverage status is inferred from the proofs.
