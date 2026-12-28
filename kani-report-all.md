# Kani 0.69.0 migration progress

Base `0f11e5058` · synced with main `85a7bfbaa` · branch `slice/kani-all` · **Gate validation complete · 172 inconclusive proofs**

The ledger has 821 rows including standalone sources, macro cases, test-only declarations and retired checks. This is broader than the original estimate of 681. A declaration alone does not establish crate linkage or verification.

| Result | Count |
|---|---:|
| pass | 554 |
| fail | 0 |
| timeout | 159 |
| out of memory | 13 |
| crash 5101 | 0 |
| does not compile | 0 |
| deleted | 95 |
| not run | 0 |

The manifest currently lists 40 fast and 514 nightly proofs. First runs use 600 seconds. Extended retries and the nightly gate allow 1,800 seconds. Both gates require Z3 on PATH for rows marked z3 (tested with z3-solver 5.5.0.0). Times include compilation and Cargo lock waits. Memory is peak child RSS in MiB. Blank RSS indicates unavailable measurements. Retry notes preserve additional capped outcomes. Mutation notes identify shared production-function witnesses.

**Validation.** All 40 fast and 514 nightly entries have exact successful logs across runs. Nightly resumed in shards across main revisions. Changed proofs were rerun after #711. The operator matrix passed after switching to symbolic selection. A runtime compiler retry needed more memory. Formatting, locked all-target workspace checks and 17 tooling tests passed. Timeouts and memory exhaustion remain outside the gate.

**CLI regression fixed with approval.** The disabled 8,192-byte assertion exposed 8,638 compact bytes for version `0.1.0` and 9,017 for 64 NULs. Shorter command summaries and compact stdout preserve the schema. The full CLI line now uses 7,798 bytes, or 8,177 with maximal escaping. All 202 filtered agent-context tests passed, including the envelope and snapshot.

**Retirements.** Cleanup #711 removed 17 more declarations, including 13 previously passing proofs. Main removed seven proofs with the unused partition module. Six detached step fixtures and five decision-table files duplicated linked checks. Eleven runtime proofs duplicated checks, used invalid admission evidence, simulated storage failures or checked trait bounds tautologically. Decision proofs, real Fjall tests or compile-time checks replaced them. Eleven storage deletions tested local arithmetic, casts, hypothetical counters or constant guard ordering. Five workspace checks searched source text and one checked synthetic error codes. Six standalone skip templates, six local admission models and one constant-only collect check were also retired. One digest proof assumed the inequality it asserted. The TSV records individual reasons.

**Solver limits.** Both protected taint accessor runs exhausted memory in propositional reduction on a 16 GiB shared runner. Both Z3 retries timed out after 1,800 seconds. Kani checks intermediate NaNs before the evaluator rejects floating zero divided by zero. The gate therefore runs all nine integer and signed-zero pairs in Rust alongside the symbolic operand proofs. The four filtered Rust tests passed. CBMC aborted with Z3 on the mixed cases, which passed with the default solver.

**Coverage gaps.** Audit examples include runtime `ActionRegistry::resolve_compile_time`, `ensure_slot_capacity`, `backpressure_threshold`, `decode_finalization_extra`, expression `next_index`, IPC `read_payload_bytes`, concurrent budget `branch_count` and `scale`, storage `decode_run_event_key`, `decode_snapshot_seq`, `decode_event_seq_for_trim`, `reserve_pending_bytes` and inline batch accounting, validation `compute_stack_depth`, `check_slot`, `check_loop_span`, and YAML depth and mapping counters. [Candidate inventory](kani-coverage-candidates.tsv) lists Rust functions with indexing, ID conversion, decoding or arithmetic syntax and no same-name production entry in the crate ledger. Indirect calls, macros and shared method names limit this screen. The three protected core files remain unchanged.

**Coordination.** Claude cleared both files. Most of the 18 unreachable agent-context checks duplicate schema and property tests. The size assertion exposed the discrepancy above. Registry coverage and maximal escaping now have explicit regressions. Version isolation and escaped size merit future symbolic coverage if the CLI adopts an explicit version bound. YAML now calls the real error mapping.
