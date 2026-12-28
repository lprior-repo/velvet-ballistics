# Kani 0.69.0: Slice 5, step 1

Synced with `origin/main` at `da85e2ccb` · branch `slice/kani-rest` · **incomplete**

**481 of the 711 requested rows are accounted for.** This branch pairs 459 clean proofs with failures of those same proofs on planted production faults and retires four duplicate missing-owner checks. Upstream retired 17 and recorded a matching mutation for the YAML admission digest proof. Of 177 originally unfinished rows, 45 now pass with a witness, eight were retired across both branches and 124 remain unfinished.

| Crate | New clean/mutant pairs | Still open |
|---|---:|---:|
| `vb_core` | 207 | 94 |
| `vb_storage` | 103 | 57 |
| `vb_runtime` | 52 | 60 |
| `vb_validate` | 47 | 19 |
| `vb_ipc` | 26 | 0 |
| `vb_expr` | 22 | 0 |
| `vb_compile` and `vb_yaml` | 1 each | 0 |

**230 still open:** 124 unfinished, 73 with no witness recorded and 33 with another proof's witness. These include protected recovery and shard paths, full-header CRC and record serialization, engine and validation solver limits, and unresolved mutations. For example, `slot_count_edge_cases` passed cleanly but its minimum-size mutants timed out. No timeout or unfulfilled cover counted as a new pair.

**Evidence review.** Checked Kani 0.69.0 / CBMC 6.11.0 results against full selector, source, harness attributes, gate stubbing, timing and satisfied covers. Failure sites include macro invocations in budget case files and the shared `check_key` assertion called by five idempotency proofs. The gate lists each passing selector once. A historical pass alone does not close a requested row.

**Scope and caller checks.** The smaller proofs call production decisions, not the whole decoder or runtime. CRC uses the software path where CPU features are stubbed. Fixed-seed budget proofs do not check randomized iteration order. Owner selection uses bounded shard fixtures. Review corrected five IPC proofs (14/14 covers reached) and the granted/exhausted budget split. Native tests rejected off-by-one stack limits at depths 64/65, a forced shard-zero owner for run 4, and a bad checksum argument at byte 16, bit 0 in the 704-flip regression. No production defect found.

**Gates.** Formatting, strict all-feature library Clippy for the eight affected crates, the runtime model replay gate, inner drift and Verus production binding passed (78 production bodies, 64 fully pinned). Storage had 2,223 passes and three ignored before the final checksum extraction. Subsequent focused runs passed 197 codec and 61 key tests. The other seven library suites passed 9,269 tests, with later focused reruns for routing and stack boundaries. Flux reported 54 checked and **37 trusted**, failing the zero-trust gate as on main. No workspace-wide test run, aggregate fast/nightly rerun, push or PR.

## Complete ledger, including rows outside the handoff

The ledger has 821 rows including standalone sources, macro cases, test-only declarations and retired checks. This is broader than the original estimate of 681. A declaration alone does not establish crate linkage or verification.

| Result | Count |
|---|---:|
| pass | 598 |
| fail | 0 |
| timeout | 115 |
| out of memory | 9 |
| crash 5101 | 0 |
| does not compile | 0 |
| deleted | 99 |
| not run | 0 |

The manifest lists 454 fast proofs (under 60 seconds) and 144 nightly proofs. Rows marked `z3` require Z3 on PATH. New batch timings measure verification seconds, not compilation. Historical wall times can include compilation and Cargo lock waits. Blank memory fields mean no per-selector measurement. No project timeout was raised.

## Historical migration notes (`slice/kani-all`)

These notes describe the earlier run, not current evidence. In particular, the two taint accessor proofs now check the production cell decisions, with separate frame API witnesses.

**Validation.** All 40 fast and 514 nightly entries have exact successful logs across runs. Nightly resumed in shards across main revisions. Changed proofs were rerun after #711. The operator matrix passed after switching to symbolic selection. A runtime compiler retry needed more memory. Formatting, locked all-target workspace checks and 17 tooling tests passed. Timeouts and memory exhaustion remain outside the gate.

**CLI regression fixed with approval.** The disabled 8,192-byte assertion exposed 8,638 compact bytes for version `0.1.0` and 9,017 for 64 NULs. Shorter command summaries and compact stdout preserve the schema. The full CLI line now uses 7,798 bytes, or 8,177 with maximal escaping. All 202 filtered agent-context tests passed, including the envelope and snapshot.

**Retirements.** Cleanup #711 removed 17 more declarations, including 13 previously passing proofs. Main removed seven proofs with the unused partition module. Six detached step fixtures and five decision-table files duplicated linked checks. Eleven runtime proofs duplicated checks, used invalid admission evidence, simulated storage failures or checked trait bounds tautologically. Decision proofs, real Fjall tests or compile-time checks replaced them. Eleven storage deletions tested local arithmetic, casts, hypothetical counters or constant guard ordering. Five workspace checks searched source text and one checked synthetic error codes. Six standalone skip templates, six local admission models and one constant-only collect check were also retired. One digest proof assumed the inequality it asserted. The TSV records individual reasons.

**Solver limits.** Both protected taint accessor runs exhausted memory in propositional reduction on a 16 GiB shared runner. Both Z3 retries timed out after 1,800 seconds. Kani checks intermediate NaNs before the evaluator rejects floating zero divided by zero. The gate therefore runs all nine integer and signed-zero pairs in Rust alongside the symbolic operand proofs. The four filtered Rust tests passed. CBMC aborted with Z3 on the mixed cases, which passed with the default solver.

**Coverage gaps.** Audit examples include runtime `ActionRegistry::resolve_compile_time`, `ensure_slot_capacity`, `backpressure_threshold`, `decode_finalization_extra`, expression `next_index`, IPC `read_payload_bytes`, concurrent budget `branch_count` and `scale`, storage `decode_run_event_key`, `decode_snapshot_seq`, `decode_event_seq_for_trim`, `reserve_pending_bytes` and inline batch accounting, validation `compute_stack_depth`, `check_slot`, `check_loop_span`, and YAML depth and mapping counters. [Candidate inventory](kani-coverage-candidates.tsv) lists Rust functions with indexing, ID conversion, decoding or arithmetic syntax and no same-name production entry in the crate ledger. Indirect calls, macros and shared method names limit this screen. The three protected core files remain unchanged.

**Coordination.** Claude cleared both files. Most of the 18 unreachable agent-context checks duplicate schema and property tests. The size assertion exposed the discrepancy above. Registry coverage and maximal escaping now have explicit regressions. Version isolation and escaped size merit future symbolic coverage if the CLI adopts an explicit version bound. YAML now calls the real error mapping.
