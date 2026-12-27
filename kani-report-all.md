# Kani 0.69.0 migration progress

Base `0f11e5058` · branch `slice/kani-all` · **incomplete**

The ledger has 811 rows including standalone sources, macro cases, test-only declarations and retired checks. This is broader than the original estimate of 681. A declaration alone does not establish crate linkage or verification.

| Result | Count |
|---|---:|
| pass | 17 |
| fail | 0 |
| timeout | 4 |
| out of memory | 0 |
| crash 5101 | 0 |
| does not compile | 1 |
| deleted | 22 |
| not run | 767 |

The manifest currently lists 4 fast and 13 nightly proofs. Times include compilation and Cargo lock waits. Memory is peak child RSS in MiB. Timeout RSS is omitted because the wrapper can miss killed descendants. The runtime compilation error records the initial run. Kani later compiled the repaired library with a different selector. No production defect has been confirmed.

**Retirements.** Five runtime proofs used invalid admission evidence, modeled disk access or tested trait bounds tautologically. Decision proofs, real Fjall tests or compile-time checks replaced them. Storage deletions tested local arithmetic, casts, hypothetical counters or constant guard ordering. Five workspace checks searched source text and one checked synthetic error codes. The TSV records individual reasons.

**Coverage gaps.** Audit examples include concurrent budget `branch_count` and `scale`, storage `decode_run_event_key`, `decode_snapshot_seq`, `decode_event_seq_for_trim`, `reserve_pending_bytes` and inline batch accounting, validation `compute_stack_depth`, `check_slot`, `check_loop_span`, and YAML depth and mapping counters. This is a partial audit. The three protected core files remain unchanged.

**Coordination.** The 18 agent-context checks and the YAML registration proof still need Claude coordination. Revive version isolation and bounded output size including escaping once a version domain is agreed. Check exit codes against the production registry. Keep static fields as schema tests and fold determinism and panic freedom into the version checks. YAML still tests a local enum.
