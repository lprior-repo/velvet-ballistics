# Kani 0.69.0: Slice 5, step 1

Synced with `origin/main` at `c2113cecf` on `slice/kani-rest`. **700/711 accounted for. 11 open.**

669 proof pairs matched against clean and mutated exports. 30 retirements include 17 from main. One more upstream pass, `engine_yaml_admission_rejects_digest_mismatch`, has an existing same-proof failure recorded by main and is not a fresh pair.

| Crate | Clean/mutant pairs | Still open |
|---|---:|---:|
| `vb_compile` | 1 | 0 |
| `vb_core` | 300 | 0 |
| `vb_expr` | 22 | 0 |
| `vb_ipc` | 26 | 0 |
| `vb_runtime` | 103 | 9 |
| `vb_storage` | 150 | 2 |
| `vb_validate` | 66 | 0 |
| `vb_yaml` | 1 | 0 |

Open by original reason: 11 unfinished, 0 without evidence, 0 caught by a different proof. Passing the clean gate alone does not settle these rows. No timeout or unsatisfied cover counts as a successful pair.

**Evidence review.** Checked Kani 0.69.0 / CBMC 6.11.0 results against full selector, source, harness attributes, gate stubbing, timing and satisfied covers. Failure sites include macro invocations in budget case files and the shared `check_key` assertion called by five idempotency proofs. The gate lists each passing selector once. A historical pass alone does not close a requested row.

**Scope and caller checks.** The smaller proofs call production decisions, not the whole decoder or runtime. CRC uses the software path where CPU features are stubbed. Fixed-seed budget proofs do not check randomized iteration order. Owner selection uses bounded shard fixtures. Review corrected five IPC proofs (14/14 covers reached) and the granted/exhausted budget split. Native tests rejected off-by-one stack limits at depths 64/65, a forced shard-zero owner for run 4, and a bad checksum argument at byte 16, bit 0 in the 704-flip regression. No production defect found.

**Ticket oracle repair.** The old expectation classified every flipped legacy value as invalid. Production also accepts the step-specific form. The new proof checks both formats and arbitrary other values, retains the flipped inputs, reaches six covers, and rejects an inverted validation predicate at both assertions. A separate mutant accepting the unrelated value 42 also failed the rejection assertion. Two single-format removal attempts timed out and are not counted. No policy was changed.

**Gates.** Review snapshot, not a green release. The integrated production binding passed (100 production bodies, 86 with all uses pinned), as did inner drift. Four admission faults, nine collection, lane and routing faults and two budget dispatch faults were rejected. Runtime models, formatting, product library Clippy with warnings denied and official Flux (9f00f61, 105 checked, zero trusted or ignored, 26 mutants refused) passed. The locked all-feature workspace at `d4e6cacb6` passed 19,630 tests across 557 summaries, with zero failures and four existing ignores. Both released-artifact compatibility and the reviewed source guard passed. No aggregate fast/nightly rerun or Kani PR.

**What the proofs cover.** The four budget bridges reached 113/113 covers, including the shared admission assertion. Ten choose-slot proofs reached 15/15 covers. The snapshot proofs compile the actual private input checks via a Kani-only path, not full hydration. Native tests exercise their public callers. A wrong error, changed ownership and missing-data checks were rejected. Protected recovery and shard implementations have not been edited to force closure.

**Why 11 remain.** Six queue and terminal-state proofs, two action-tracker proofs, two empty-events callers and the snapshot dimension proof timed out. The runtime empty-events retry reached the 600-second outer limit even with one checked unwind and an empty slice. Splitting these decisions further would require changes under the protected shard types or storage recovery paths. No such change is included. Three native runtime regressions rejected ten individual faults in queue depth, FIFO capacity, terminal membership, cleanup and error priority. The recovery regressions check ownership, missing evidence, dimensions and matching action pairs. These results are supplementary, not Kani passes.

**Review follow-up.** The initial `set_pc_rejects_out_of_bounds` mutation rejected a valid PC. A fresh fault passing one *extra* step instead admitted the first illegal PC. The exact proof passed in 4.830s and rejected that fault at the `InvalidProgramCounter` assertion in 5.487s. Splitting queue construction by capacity and reducing tracker keys to concrete boundaries still timed out. An experimental observer that failed if empty input reached seed construction also timed out. None of those trial edits ship.

**Census runner defect.** The default instrumented build exposed only 66 of 70 named tests. The four missing replays belong to `handled_failure_crash_matrix`, `recovery_cuts`, and `vb_7x0ol_probe_registered_executor`. The full runner now builds these targets too and uses consistent byte ordering for `sort` and `comm`. The four exact tests passed and recorded 77 function hits. Removing each target from discovery loses one, one and two tests respectively. These measurements do not claim ownership of the underlying recovery work.

**Census remeasurement.** At `4a44e996b` the 70 distinct named tests all passed in instrumented batches. LLVM observed 684 replay/function pairs and confirmed all 357 listed ones after replacing stale collect/reduce names. We did not add the other 327 incidental hits. LoopDrive entered all three iteration functions and five of six for-each functions, not `for_each_next`. All 89 `dst` tests passed. The census, handler, engine and decoder outputs matched their checked-in files byte for byte.

**Full runner check.** At `4aec858d2`, `scripts/measure-census-coverage.sh` passed in check mode with a fresh instrumented target directory: all 70 replays ran, all 357 ledger entries were confirmed and 327 incidental hits stayed unlisted. Reusing objects built in another checkout had attributed 39 hits to the old source path. The runner now checks Cargo's `profile.test` rather than `target.test`: across seven build streams it selected 195 test executables and excluded 18 non-test binaries. Reverting the filter sent `--list` to the product CLI, which exited 2.

**Verifier source review.** The workspace detected a stale source pin after the workflow and validation helper extractions. Reviewed the step/index and region checks, accessor and slot bounds, node dispatch, loop spans, capability checks and conflict mapping. The rules, first-error order and payloads are unchanged. An old/new comparison of Gate 10 on 288 `ReduceStart` cases matched exact results and diagnostics, including constant 5 with only 3 constants. Only `REVIEWED_SOURCE` changed, not the artifact rules identifier.

**Open selectors (not counted).** Use the exact names below to locate the rows in the ledger.

- vb_runtime: verify_is_queue_full_consistent_with_length
- vb_runtime: verify_queue_remaining_capacity_never_overflows
- vb_runtime: verify_action_replay_tracker_is_resolved_after_mark_completed
- vb_runtime: verify_action_replay_tracker_mark_failed_marks_resolved
- vb_runtime: verify_empty_events_returns_no_recovery_data
- vb_runtime: kani_terminal_membership_cannot_coexist_with_runtime_state
- vb_runtime: kani_terminal_state_rejects_pending
- vb_runtime: kani_terminal_state_rejects_runtime_state
- vb_runtime: kani_vb4969v_terminal_membership_excludes_runtime_state_minimal
- vb_storage: hydrate_run_frame_from_events_precond_empty
- vb_storage: hydrate_run_frame_overflow_dimension

## Complete ledger, including rows outside the handoff

| Result | Count |
|---|---:|
| deleted | 108 |
| pass | 702 |
| timeout | 11 |

Of 821 ledger rows, 702 are in `kani-gate.tsv`: 635 under 60 seconds and 67 nightly. Timings are verification seconds, not compilation time. Rows marked `z3` require Z3 on PATH.

## Historical migration notes (`slice/kani-all`)

These notes describe the earlier run, not current evidence. In particular, the two taint accessor proofs now check the production cell decisions, with separate frame API witnesses.

**Validation.** All 40 fast and 514 nightly entries have exact successful logs across runs. Nightly resumed in shards across main revisions. Changed proofs were rerun after #711. The operator matrix passed after switching to symbolic selection. A runtime compiler retry needed more memory. Formatting, locked all-target workspace checks and 17 tooling tests passed. Timeouts and memory exhaustion remain outside the gate.

**CLI regression fixed with approval.** The disabled 8,192-byte assertion exposed 8,638 compact bytes for version `0.1.0` and 9,017 for 64 NULs. Shorter command summaries and compact stdout preserve the schema. The full CLI line now uses 7,798 bytes, or 8,177 with maximal escaping. All 202 filtered agent-context tests passed, including the envelope and snapshot.

**Retirements.** Cleanup #711 removed 17 more declarations, including 13 previously passing proofs. Main removed seven proofs with the unused partition module. Six detached step fixtures and five decision-table files duplicated linked checks. Eleven runtime proofs duplicated checks, used invalid admission evidence, simulated storage failures or checked trait bounds tautologically. Decision proofs, real Fjall tests or compile-time checks replaced them. Eleven storage deletions tested local arithmetic, casts, hypothetical counters or constant guard ordering. Five workspace checks searched source text and one checked synthetic error codes. Six standalone skip templates, six local admission models and one constant-only collect check were also retired. One digest proof assumed the inequality it asserted. The TSV records individual reasons.

**Solver limits.** Both protected taint accessor runs exhausted memory in propositional reduction on a 16 GiB shared runner. Both Z3 retries timed out after 1,800 seconds. Kani checks intermediate NaNs before the evaluator rejects floating zero divided by zero. The gate therefore runs all nine integer and signed-zero pairs in Rust alongside the symbolic operand proofs. The four filtered Rust tests passed. CBMC aborted with Z3 on the mixed cases, which passed with the default solver.

**Coverage gaps.** Audit examples include runtime `ActionRegistry::resolve_compile_time`, `ensure_slot_capacity`, `backpressure_threshold`, `decode_finalization_extra`, expression `next_index`, IPC `read_payload_bytes`, concurrent budget `branch_count` and `scale`, storage `decode_run_event_key`, `decode_snapshot_seq`, `decode_event_seq_for_trim`, `reserve_pending_bytes` and inline batch accounting, validation `compute_stack_depth`, `check_slot`, `check_loop_span`, and YAML depth and mapping counters. [Candidate inventory](kani-coverage-candidates.tsv) lists Rust functions with indexing, ID conversion, decoding or arithmetic syntax and no same-name production entry in the crate ledger. Indirect calls, macros and shared method names limit this screen. The three protected core files remain unchanged.

**Coordination.** Claude cleared both files. Most of the 18 unreachable agent-context checks duplicate schema and property tests. The size assertion exposed the discrepancy above. Registry coverage and maximal escaping now have explicit regressions. Version isolation and escaped size merit future symbolic coverage if the CLI adopts an explicit version bound. YAML now calls the real error mapping.
