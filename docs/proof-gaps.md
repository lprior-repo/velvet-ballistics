# Proof gaps: what is proved about what

Base: `91094e5a` (rebased from `8fbdb0ad`). Evidence: `evidence/assurance-2026-12-15/proof/*.log` (each file's first line is the command, last line `exit=<code> wall=<s>`). Logs 01-22 were produced at `8fbdb0ad`; the specs, scripts and Verus inputs they cover are byte-identical at `91094e5a` except `scripts/timer-oracle.rs` (re-run, log 42). Logs 30-32, 40-43 were produced at `91094e5a`.

Rules for reading this document. Bounded model checking explores every state inside the stated constants and nothing else; it is not a proof about the implementation. A "replay" ties a model's transition graph to Rust only for the transitions that the fixture lists. A Verus proof with `#[path]` to a production file verifies that file's code; one using `assume_specification` over an `extern_*.rs` companion trusts the stated specification of the production function and proves things about the surrounding model.

## 1. Tooling status on this machine

| Item | Result | Log |
| --- | --- | --- |
| `verusfmt` | `cargo install verusfmt --locked` succeeded (v0.7.5) | 00 |
| Installed Verus `0.2026.05.05.d03e906` vs repo proofs | `queue_crash.rs` (uses `ISet`, absent from this vstd), `shard_reservations.rs` and `timer_authority.rs` (type inference errors, `Ok(current)` / `(None, None)`) do NOT compile with the installed Verus. These are exactly the three "strong binding" proofs (PO-VERUS-032/033/034). The other 35 targets that ran (35 `verification results ... 0 errors` lines in the log; try_from_parts and idempotency_replay_tracker use native-binding variants) verify with 0 errors. | 20, 21 |
| `scripts/verify-verus.sh` | fails fast at `queue_crash.rs`; a copy that only continues past per-target failures (log 21) shows every other target passing | 20, 21 |
| `scripts/check-verus-production-binding.sh` | fails at its first step (`queue`) with Verus `0.2026.05.05.d03e906` | 22 |
| Verus `0.2026.12.13.c2ee748` (Rust 1.100.1), run by the lead at `91094e5a` | `bash scripts/verify-verus.sh` exits 0 with 38 passing targets and 0 errors; `scripts/check-verus-production-binding.sh` exits 0 (STRONG 4, WEAK 33, VACUUM 0) | `proof-lead/verify-verus-91094e5a.log`, `proof-lead/verus-binding-91094e5a.log` |

Consequence: the Verus results depend on the Verus release, and the repository does not pin one. The three strong-binding proofs (queue, reservations, timer) need a release newer than `0.2026.05.05.d03e906`, the version named in `to-fix/wave3/agent-09-verus.md:4`; they verify with `0.2026.12.13.c2ee748`. Until a Verus version is pinned next to `rust-toolchain.toml`, a Verus pass is evidence only for the named release.

## 2. Verus obligations (`contracts/proof_obligations.yaml`, `verus_registry`)

Binding classes. DIRECT = proof file `#[path]`-includes the production source and calls it, with `verus_spec` on the production fn (no assumed spec). EXTERN = `#[path]` to `extern_*.rs` plus `assume_specification` (specification of the production function is trusted; only the surrounding model is proved). MODEL = re-implementation in the proof file with no production body checked. Counts of `assume_specification` come from `grep -c` of the proof files. Only the areas the task named are listed; PO-VERUS-001..009, 024..029 (budget arithmetic, frame, compiler) are out of scope here.

| Obligation | Proof file | Binding | Caller obligations no proof/test enforces | Assumptions |
| --- | --- | --- | --- | --- |
| PO-VERUS-034 timer generation | `verification/verus/timer_authority.rs` | DIRECT: `next_generation`, `matches_generation`, `journal_generation` in `crates/vb_runtime/src/shard/timer_authority.rs`. Both callers are source-pinned (text compare) by `crates/workspace_tests/src/bin/dst-verus/timer.rs:28-66` (`SCHEDULE`, `RESTORE`) | (a) `boundary_seq` passed by `restore_recovered_timer` (`shard/lifecycle/chunk_001/resume_helpers.rs:22`) really is the schedule row's sequence; (b) `preceding_events` in `scheduled_timer_generation` (`shard/lifecycle/timer_resolution.rs:85`) equals the number of staged rows before the schedule in the batch (`chunk_005.rs:89` passes `journal_events.len()`); (c) caller retains the retired generation across removal; (d) volatile (non-storage) path uses `next_pending_timer_generation`, not covered | Append-only non-wrapping log; `cursor + offset == boundary` is a `requires` of the proof, not proved of the runtime. Does not cover queue delivery, clock |
| PO-VERUS-033 reservation arithmetic | `shard_reservations.rs` | DIRECT: `dimension::add_dim/sub_dim/fits` in `crates/vb_core/src/budget/dimension.rs` | Conversion to named resource errors is Rust outside the proof (pinned by `dst-verus` source drift check only); that release is called exactly once per reserve | One u64 dimension; no multi-dimension or multi-run composition |
| PO-VERUS-032 queue group selection | `queue_crash.rs` | DIRECT: `selection::select_group` in `crates/vb_storage/src/queue/writer/group/selection.rs`. The durable-prefix claim is a MODEL over sets (`ISet`) of row offsets | `flush.rs` commit-before-retire order; correct span decoding; the caller that stages groups; Fjall atomicity | Single writer, immutable distinct rows, atomic durable union on commit, persistence across restart (header comment, lines 1-9). Not proved: Fjall, control flow, liveness |
| PO-VERUS-031 append_strict commit | `vb-6da68-append-strict-commit.rs` | EXTERN (1 assumed spec, `extern_vb_6da68_append_strict.rs`) | Fjall `commit()` really fails closed; sync mode | The Fjall contract itself is assumed |
| PO-VERUS-018 recovery boundary | `recovery_verification.rs` (+ `_production_strong_bind_recovery.rs`) | EXTERN, 15 assumed specs, plus a production-bridge file | `complete_scalar::replay_complete_scalar` is NOT covered (see section 4); decisions are about digest/refusal classification, not wait replay | Assumed specs for `recovery/types/*` fns |
| PO-VERUS-020 replay tracker | `idempotency_replay_tracker.rs` | EXTERN (5 assumed) | `consume_retry` is a set model | Tracker contracts assumed |
| PO-VERUS-030 cancel/kill lattice | `cancel_kill_lattice.rs` | EXTERN (2 assumed) + `production_inner` copy | The production handler `shard/lifecycle/chunk_002.rs` is not the verified body | Spec of handlers assumed |
| PO-VERUS-021 IPC capacity | `ipc_capacity_bounds.rs` | EXTERN (7 assumed) | Decoder callers | |
| PO-VERUS-022 IPC runtime transitions | `ipc_runtime_transitions.rs` | EXTERN (6 assumed) + `production_inner` | The reactor/event loop that feeds events to `ipc_refinement.rs` is unverified | Refinement of a status enum, not of I/O |
| PO-VERUS-023 IPC strict-admission gate | `ipc_strict_admission.rs` | EXTERN (3 assumed) | Wire decoding to the booleans | |
| PO-VERUS-010..017 admission | `admission_artifact_model.rs`, `capability_artifact_model.rs`, `accepted_artifact_admission_decision.rs`, `accepted_run_atomic_admission.rs`, `accepted_envelope_model.rs`, `accepted_cli_digest_binding.rs`, `strict_admission_witness.rs`, `idempotency_decision.rs` | EXTERN (1-7 assumed specs each) | Atomicity of the durable admission batch (PO-VERUS-013 only checks preconditions on a model of it); line-number citations in PO-VERUS-015/017 drift silently | Assumed specs of production decision functions |
| retry (no Verus obligation) | none | Retry authority has TLA+ (`RetryFSM`, `RetryJournal`) and `consume_retry` is a set model in PO-VERUS-020 | | |

Not covered by any Verus obligation: wait/timer replay in recovery, shard migration, shutdown, reactor loop, Fjall flush ordering, clocks.

## 3. TLA+ specs

All runs use `-workers 1 -seed 0 -fp 0`. "Gate" = checked by a script wired into `moon run :ci` through `verify-dst-models` (`.moon/tasks/all.yml:436-449`, which now runs six runners) or `verify-tlc`.

| Spec | Bounds (cfg) | Safety | Liveness / fairness | Abstracts away | Rust replay of its transitions | States gen/distinct/depth (log) |
| --- | --- | --- | --- | --- | --- | --- |
| `specs/TimerAuthority` | 2 generations, inbox <= 2, one run | `TypeOK`, `GenerationAdvances`; action props `EnqueueAuthority`, `DispatchAuthority`, `ResolutionHistory`, `AutoPriority` | none | Journal writes atomic, no crash, no early fire, no clocks | `repeated_timer_dst_replays_every_tlc_edge` (`repeated_timer_dst.rs:426`): 53 traces / 22 states, pinned `prop_assert_eq!(seen.len(), 53)` (`:439`); fixture regenerated and diffed by `check-timer-model.sh` (reproduced, logs 11b, 42) | 54/22/6 (01) |
| `specs/StrictTimerRecovery` | one run, restarts <= 2, one refused follow-up batch (schedule OR finish), stale first-token delivery, terminal reopen; journal at row granularity (length 9/10/12/13/16) | `Boundaries`, `Agreement` (live frame = `Cold(journal)`) | `Completion == <>[]live.done` under `WF(Service)` only; faults are optional, finite; rejected stale deliveries may loop | Torn writes, queued/duplicate deliveries (no FIFO), >2 restarts, >1 refusal, cancellation, clocks, migration; `Cold` counts rows by tag, it does not call Rust | `strict_timer_dst_replays_recovery_edges` (`strict_timer_recovery.rs:303`): pins `split_whitespace().count() == 247` (`:307`) and `seen.len() == 69` (`:313`), duplicate traces rejected; script `check-strict-timer-model.sh` pins 70/33 | 70/33 (40) |
| `specs/WaitRecovery` (corrected at `c2bdde1c`+) | optional Reopen <= 3 (a restart of a blocked R1/R2 run is uncounted), arms <= 2 (schedule or finish batch), ONE FIFO of 2 shared by Submit and deliveries, duplicate Submit enqueues after admission <= 3, five boundary rows | `TypeOK`, `JournalPrefix`, `AtMostOneResolution`, `NoResolutionWithoutSchedule`, `VolatileIsRecOfDurable`, `ExecutedBound`; action props `JournalGrows`, `StaleNeverChangesJournal`, `RefusalLeavesOnlyResolution`, `DispatchAuthority`, `EnqueueAuthority`, `FullQueueRejects`, `IdleTickFiresDue`, `PausedIdleTickIsNoop`, `ReopenRebuilds` | `Termination == <>(journal = Done)` under `WF(first Submit) /\ WF(Tick) /\ WF(Reopen of a blocked run)`; an idle Tick cannot leave R1/R2; unbounded duplicate Submits starve the idle tick (TLC counter-example), hence the duplicate bound; stale fires unfair | Row granularity inside a batch, torn writes, cancellation, clocks (all deadlines "now"), migration, refusals during recovery | none in TLA terms; `wait_recovery.txt` (820 transitions / 130 observable states) is compared by the Rust wait simulation (`wait_sim_dst_tla.rs`) | 75675/13390/16 (50, 53) |
| `specs/QueueCrash` | 4 events, groups [0,1,3,4], 2 crashes | `NoDuplicates`, `AtomicPrefix`, `AcknowledgedRowsCommitted`, `FinishedCorrectly`; `PrefixMonotonic` | `EventuallyFinished` under restart fairness | Fjall; group staging in memory | `crash_dst::durable_prefix_recovers_at_every_boundary` (ran, log 18) and `replay_survives_second_crash` (`#[ignore]`, ran with `--ignored`, log 19, 77s). Row index by ordinal (`crash_dst.rs:177-192`); NOT pinned: no row-count assert, an extra row is ignored | 71/47/14 (02) |
| `specs/ShardReservations` | baseline Steps and runtime Steps; capacity small | `ExactOwnership`, `DurableAdmissions`, `ExactCount`, `ExactUsage`, `TypeOK`, `WithinCapacity`; `RefusalPreservesLedger`, `RestartPreservesCapacity` | none | Real quota dimensions, multiple shards | `replay_projected_reservation_matrix` (`aggregate_admission_dst/shard_reservations.rs:257` pins 35); recovery matrix test | 17843/1717/12 and 18675/1829/12 (03, 04); 35-row fixture regenerated identical (13) |
| `specs/RetryJournal` (+ `_test`) | width 1 / 2 | stored-event, duplicate matches stored event, no insertion on accepted duplicate | none | Fjall | `cargo dst replay-retry`: pinned `CASES = 5_296` (`workspace_tests/src/bin/dst/retry_journal.rs:24,39-40`) plus a unit test; projection program also checks TLC counts and an independent oracle (`verification/retry-journal-project.rs`). No checked-in fixture: the file is regenerated each run from TLC | 13713/857/5; 173601/5425/5 (06); replay 5296 passed (14, 15) |
| `specs/RetryFSM` (+ `_test`) | 2 runs, 2 steps, 2 attempts | `NoDoubleRetryAfterExhaustion`, `RetryExhaustionIsTyped`, `NoSilentSaturation`, `FramePCResetOnRetry` | `EventuallyTerminalOrExhausted` under `Fairness` | Timers | none | 10713/1764/15; 289/72/10 (05) |
| `specs/ResumeStateMachine` | 2 runs, journal 5, oplog 10 | six resume/append invariants | none | | `runtime_strict_resume_crash_prefix.rs` references it; no fixture-bound replay | 36221/12552/13 (07) |
| `verification/tla/WorkflowBoundedAdmission`, `IdempotencySafety` | root cfgs only | per spec | none | | none | 2589/1520/7 (08); 986/306/7 (09) |
| `specs/LifecycleJournal`, `AskAnswerLifecycle`, `admission_header_before_ack` | root cfgs | per spec | none | | none; not referenced by any script, task or test, so they are never re-run by a gate | 1821659/987683 (AskAnswer), 138259/40817 (LifecycleJournal), 25/13 (admission) (10) |
| `specs/tla/AttemptTracking` | runs {1,2}, steps {1,2}, 1 action, attempts <= 3, events <= 6 | `StaleCompletionRejected`, `AttemptMonotonic`, `PendingMatchesHistory` | action props only (`CurrentCompletionAccepted`...) | | none (script header: "No ... Rust equivalence claim") | 3553/1877 (41) |
| `specs/tla/RecoveryReplay` | 1 run, steps {1,2}, 1 action, attempt 1, events <= 4 | `NoDuplicateNonIdempotent`, `ReplaySafe` | `RecoveryProgress` | Only `replay_events`; says nothing about `complete_scalar`; no waits | none | 22977/18297 (41) |
| `specs/tla/ShardOwnership` | 2 runs, 3 shards | `SingleOwner`, `RunOnExactlyOneShard`, `NoPendingTransferConflict`; `TransferConsistency` | none | Pending-timer transfer is not modelled | none | 312/127 (41) |
| `specs/tla/ShardScheduler` | 2 shards, 2 runs, capacity 2, <= 5 accepted | `QueueBounded`, `Accounting`; `TickSafety`, `StopSafety` | `TickAllProgress`, `ShutdownProgress` | Real tick loop; clocks | none | 3710/1585 (41) |
| remaining `specs/tla/*` (e.g. `BoundedAdmission`, `BudgetArithmetic`, `TaintLattice`, `StepState`, `RecoveryReplayFull*`), `specs/idempotency_gate`, `specs/vb_qi37_2_5` | various | | | | none | not run here; not wired into any gate |

Reproduction details. Every pinned TLC state count in the scripts matched exactly (logs 01-07, 40, 41). `scripts/check-runtime-models.sh` was run unmodified (it has no mutants; log 41, exit 0). `scripts/check-strict-timer-model.sh` was run unmodified (log 40, exit 0).

### Fixture pinning answers (does the pipeline regenerate from TLC, does Rust pin counts)

| Model | Regenerates from TLC and diffs checked-in fixture? | Rust pin that fails if a transition or test disappears |
| --- | --- | --- |
| Timer | Yes: `check-timer-model.sh:68-74` dumps dot, runs `scripts/timer-oracle.rs`, `diff -u` against `timer_authority.txt`. Reproduced identically (11b, 42) | `repeated_timer_dst.rs:439` `seen.len() == 53`, plus `prop_assert!(... seen.insert(trace))` rejects duplicates. A removed fixture line gives 52 and fails. The test name is in `required.txt:60` so deleting the test is caught by the DST runner |
| Strict timer | Yes (`check-strict-timer-model.sh`, diff of 69 lines); script pins 70/33 | `strict_timer_recovery.rs:307,313`: 247 edge tokens and 69 distinct traces. `required.txt:67` |
| Queue crash | Yes: `check-crash-model.sh` diffs `crash_prefixes.txt` (9 lines, reproduced, log 12) | Not pinned by count. Rust reads row `nth(ordinal)` and column `ordinal+1` (`crash_dst.rs:177-192`); a missing row errors, an extra row or a changed row not visited is NOT detected. Risk: low (the fixture is regenerated and diffed in the gate, but the Rust side would not notice if the cut list grew) |
| Reservations | Yes: `check-reservation-model.sh` diffs `shard_reservations.txt`. Reproduced (13). The oracle's `root` argument also builds mutants, which were skipped | `shard_reservations.rs:257` `compare(seen.len(), 35)`; `required.txt:26` |
| Retry journal | Yes, fresh each run (`retry-journal-project.rs`); no checked-in file. Projection pins TLC counts and builds an independent oracle (`expected()`), checks row equality and outcome counts. The projection binary also contains in-memory row-perturbation "controls" (lines ~189-205); they cannot be skipped without editing the program and ran | `retry_journal.rs:24,39-40` `CASES = 5_296`; unit test `tests.rs:rejects_truncated_noncanonical_or_duplicate_input` |

## 4. Unverified control flow, in risk order

1. **Cold recovery of waits (`crates/vb_storage/src/recovery/**`, `complete_scalar.rs`).** `replay_complete_scalar` is gated by `eligible()` (`complete_scalar.rs:101-212`): any retry event, input slot, error slot, list/object/blob slot, mixed repeat+action plan, non-first attempt, or a plan with waits but no replayable wait returns `None` and falls to a different (summary) path. The wait branch (`K::WaitUntil` at :155, `has_replayable_wait` at :215) is exercised by `strict_timer_dst_reopen_*` and the StrictTimerRecovery replay only for one fixed workflow. Nothing binds the Rust function to `StrictTimerRecovery.Cold` or `WaitRecovery.Rec`: the only link is the executable replay of the 69 witnesses, which checks (pc, executed, token) at each witness, not the function. This is the bug class that was just fixed ("consecutive WaitUntil restart"). Other wait shapes (Ask with deadline, WaitUntil in branches or repeats, three or more waits, waits after actions) are unmodelled.
2. **Shard migration of pending timers** (`runtime/tick.rs:111`, `migrate_shard`, `transfer_pending_commands_to`). `ShardOwnership` has no timers; `migrated_timer_dst_rejects_prior_owner` is a single example. Generation tokens are per shard counters on the volatile path.
3. **Fjall flush/commit ordering and torn writes.** PO-VERUS-031/032 assume atomic commit; `QueueCrash` models atomic prefix. Torn tail is covered by an `#[ignore]` test (`torn_tail`, run by `check-dst.sh`), not by a model. R2 + Finished atomicity is an assumption of `WaitRecovery` and a non-assumption of `StrictTimerRecovery` (separate batches); the Rust batch layout is not proved either way.
4. **IPC reactor.** Only status refinement and capacity arithmetic have proofs; event loop, partial reads, backpressure and shutdown interplay have no model.
5. **Shutdown** (`runtime/shutdown.rs:91`, `tick_shard_shutdown`): `ShardScheduler` gives `ShutdownProgress` for an abstract scheduler only; draining the journal writer (`drain_for_shutdown`) has no model.
6. **Clocks.** Every timer model abstracts time to "already due"; early fires, drift, saturating deadlines (`await_deadline_tests`) are example tests only.
7. **Retry-timer recovery** is excluded from `eligible()` (`RetryTimerScheduled`), so retry waits recover through a path with no TLA+ binding beyond `RetryJournal` insert semantics.

## 5. Critical review of `StrictTimerRecovery`

* Bounds: one run, restarts <= 2, at most one refusal, only the first token is re-presented stale. `Cold(h)` is defined from row tags (counting `Start*` rows for charge) and so re-states the intended recovery rule; it is not extracted from `complete_scalar.rs`.
* `Agreement == live = Cold(journal)` holds in the model by construction of `Drive`; its value is that the two independently written definitions agree on every reachable prefix.
* Fairness: only `WF(Service)` (recover a refused batch or service a due timer). It excludes the stale loops from the progress claim and permits infinite faults only if the bound is ignored; because restarts are bounded, `<>[]done` is not a strong claim about arbitrary fault schedules.
* Out of scope (confirmed from the header and actions): torn writes, manual resume, cancellation, queued duplicate deliveries / FIFO, more than 2 restarts, more than one refusal, clocks, migration.
* Replay pin: 69 distinct traces and 247 tokens are asserted in Rust; a missing or extra edge changes the count or a trace fails to apply.

## 6. How `WaitRecovery` complements it

State mapping on the shared subset (Strict journal length -> WaitRecovery durable phase, live frame `(pc, charged/executed)`): 9 -> W1 `(1,2)`; 10 -> R1 `(2,2)`; 12 -> W2 `(2,3)`; 13 -> R2 `(3,3)`; 16 -> Done `(3,4)`. Strict `Cold` equals `Rec(journal)` in `WaitRecovery.tla` (pc from last row, executed = 2*S1 + S2 + F). `WaitRecovery` adds: FIFO of queued deliveries (bound 2) with dispatch-time recheck, 3 reopens, 2 refusals including the finish batch (`ArmFinishRefusal`), `Submit`. The sanity check that the invariant can fail: two deliberately broken recovery mappings (charge of S1 reduced to 1; pc of S2 reduced to 1) in a throwaway copy under `/tmp` each violated `VolatileIsRecOfDurable` (logs 51, 52 against the corrected model; earlier runs 31, 32). The restriction-to-Strict-bounds inclusion is argued, not mechanically checked. Assumptions are in the module header (A1-A7). Corrections made after comparison with the production reference model (`wait_sim_dst_model.rs` `contract:` comments):

1. **Reopen completes recovery.** `Reopen` now appends the next batch: R1 -> W2 (executed 3), R2 -> Done (executed 4); `ReopenRebuilds` checks the appended rows are exactly `NextBatch(journal)` and `VolatileIsRecOfDurable` checks the frame equals `Rec` of the NEW prefix.
2. **Old assumption A3 was false and is removed.** An idle Tick in R1/R2 is a no-op (`PausedIdleTickIsNoop`). Progress from a blocked run needs Reopen, so `Termination` uses `WF(Reopen of a blocked run)`. The blocked-run restart is not charged against `MaxReopen`; otherwise exhausting the bound would leave a blocked run forever and liveness would be false. This is an assumption that a blocked process is eventually restarted.
3. **Idle Tick fires due waits.** With an empty FIFO an idle Tick dispatches the pending wait (`IdleTickFiresDue`), because the harness pins every deadline to now.
4. **Submit is a FIFO entry `U`.** Enqueue checks only the bound (`QueueFull`); admission is decided at dispatch (first Submit admits, later ones are `Rejected`). The old `submitted` flag is gone: `New` means journal empty. Fire at a full FIFO is `QueueFull` after the identity check. `Arm*` while armed is accepted (two independent flags, bitmask 3). Liveness needs the duplicate-Submit bound: an unbounded flood keeps the FIFO non-empty and starves the idle tick.
## 7. Part 4: caller audit of `journal_generation`

Callers: `shard/lifecycle/timer_resolution.rs:85` (live scheduling) and `shard/lifecycle/chunk_001/resume_helpers.rs:22` (recovery). Both are covered by the production-binding source pin in `crates/workspace_tests/src/bin/dst-verus/timer.rs` (`SCHEDULE` and `RESTORE` constants, `lifecycle_includes` check that both files are unconditionally `include!`d) and by the proof's `journal_rearm`, which shows live (`cursor`, `offset`) and recovered (`boundary`, 0) agree when `cursor + offset == boundary`. Unproved: (1) `boundary_seq` supplied by `open_wait_restore.rs:98,111` equals the sequence of the schedule row, not the resolution row or the batch start; (2) `journal_sequence_for(run)` at schedule time equals the next appended sequence (single writer, no interleaved appender); (3) `preceding_events` counts exactly the rows staged ahead of the schedule; (4) the wait row's sequence is preserved across migration; (5) the volatile branch (`storage_journal().is_none()`) uses a different allocator with no proof. The pin is a text comparison, so a semantically different caller edit that still matches the text cannot happen, but a changed upstream producer of `boundary_seq` is invisible to it. Production code was not changed.

## 8. Gaps closed in this change

* New bounded model `specs/WaitRecovery.tla/.cfg` for consecutive waits across crashes with one shared command FIFO (Submit and deliveries), 3 optional reopens, 2 refusals including finish; corrected against the production reference model (four contradictions, section 6); 75675 generated / 13390 distinct / depth 16, all invariants and `Termination` pass (log 50; `scripts/check-wait-recovery-model.sh` log 53).
* Observable transition fixture `crates/vb_runtime/tests/fixtures/wait_recovery.txt` plus projection program `verification/wait-recovery-project.rs`, ready to be bound to a Rust simulation (not yet bound).
* Every pinning claim above is now answered with file and line.

## 9. Remaining gaps in risk order

1. `complete_scalar` wait replay is not bound to any model function; only 69 witnesses of one workflow.
2. Pending-timer shard migration is unmodelled.
3. The Verus release is not pinned: the strong-binding proofs fail with `0.2026.05.05.d03e906` and pass with `0.2026.12.13.c2ee748`.
4. `scripts/check-wait-recovery-model.sh` now runs `WaitRecovery` in the model gate and regenerates the fixture; how far the Rust wait simulation agrees with `wait_recovery.txt` is recorded in section 10.
5. R2/Finished batch atomicity, torn writes, Fjall ordering: assumed, not proved.
6. IPC reactor, shutdown draining, clocks: no model.
7. `crash_prefixes.txt` has no Rust-side count pin; `LifecycleJournal`, `AskAnswerLifecycle`, `admission_header_before_ack`, most of `specs/tla/*` are in no gate; four newly reworked `specs/tla` models have no Rust replay.

Note: `contracts/proof_obligations.yaml` was not changed. Its `verus_registry` entries require a `verus:` target and `production:` file, and `verify-verus.sh` selects every `verus:` entry; a TLA+-only obligation does not fit that schema additively, so WaitRecovery is described here instead.

## 10. Rust wait simulation against the two wait models

`wait_sim_dst` drives the production runtime on real Fjall and compares every step with a reference model written as plain Rust data (`crates/vb_runtime/src/runtime_tests/wait_sim_dst_model.rs`). At 128 cases it exercises all 1,064 reachable model transitions and all 11 fault classes with no divergence. The digest is identical across repeated runs.

* `wait_sim_dst_agrees_with_strict_timer_model` translates all 69 `StrictTimerRecovery` witnesses into simulation schedules. The reference model accepts each one and ends in the phase the witness implies.
* `wait_sim_dst_agrees_with_wait_recovery_model` compares the 820 `WaitRecovery` transitions with the reference model. All 820 agree. The test also pins 90 model moves and 10 model states that the fixture omits, and shows by search that each needs a third arm, which the TLC bound of two excludes.

The first version of `WaitRecovery` disagreed with the reference model on 54 of 195 transitions. Three classes contradicted the runtime: reopen left a paused run unchanged, an idle tick re-drove a paused run, and an idle tick did not fire a due wait. The spec was corrected and the comparison re-derived from scratch. This is the only link between `WaitRecovery` and the implementation. It covers the transitions in the fixture and nothing beyond its bounds.

## 11. Incomplete success at the recovered program counter

At `55bb5a4fa` the seven-row prefix ending at `StepSucceeded` was classified as resumable. The next tick journaled a second `StepStarted` for that step and then failed the run. The step body did not run again, and no second slot write or success row appeared.

At the usual tick budget, `strict_restart_matrix_commit_boundaries_are_atomic_batches` observes commits at 4, 9, 10, 12, 13 and 16 rows. With `step_budget_per_tick = 1`, the strict runtime commits exactly the seven rows that truncation would leave. `strict_restart_matrix_replays_ambiguous_one_step_budget_cut` checks this equality, the live and recovered frames at step 1, and the finished journal after two cold opens.

The same stale program counter affected bound gates. Approval after a restart recorded a second start at step 15 and failed. Live approval continued at step 16. The two `bound_gate_approval_continues_after_last_success` tests check all 34 starts and successful completion.

For eligible scalar workflows, replay now checks the completed step against the compiled plan even before the first wait or under a gate. A gate or resume marker contributes no control edge. With only a summary and no suspension, `missing_step_successor` checks for durable success at the recovered program counter. Recovery refuses that case using the existing runtime reason field. Unsupported histories can still lose availability. The storage state and wire format are unchanged. The atomic wait models do not explore partial batches or gate approval. The evidence here comes from Rust regression tests.

Another one-step cut used a retained numeric input. The previous summary path evaluated the expression without loading its input slot. Replay of an eligible scalar success now validates the retained roots against the admission digest and declared taints. The IPC regression checks both the resulting value and the journal suffix. This path does not extend replay to unbound inputs or arbitrary owned values.

Two neighbouring prefixes, ending at `StepStarted` or `SlotWritten` for step 0, are also resumable. Their next tick fails the run durably without restarting the step.

## 12. Recovery defects found by the commit-boundary census

`commit_boundary_census` crashes twelve workflow shapes at every commit boundary on real Fjall (see `docs/deterministic-simulation.md`). No model covers these paths: `StrictTimerRecovery` and `WaitRecovery` describe one scalar-replay workflow, and `RecoveryReplay` has no waits, asks or summary path. The findings came from executing production code, not from a proof.

Fixed, each with a census test that failed before the fix (the first two at `dd6ba1a5`, the third at `e5d0a2af`):

| Defect | Reachable by | Fix |
|---|---|---|
| A summary-path plan restarted a completed action or an answered timed ask and failed the run, or reported a pending timer for a resolved wait | one crash between the completion batch and the continuation batch, for a plan with input slots, an error handler, a retry or a timed ask | `recovery/full/completed_continuation.rs`: the seed continues at the step's unconditional successor |
| The attempt after a recovered retry timer reused the failed attempt's fencing token | one crash while the retry timer is pending | `retry_delay_recovery.rs`: the counter is restored from the failed ticket |
| Summary-path hydration restored no counters: after recovery at a pending ask, action or wait the frame had executed 0 and parallel limit 65,535, the action sequence number restarted, and a retry scheduled afterwards was rejected by the next recovery | one crash at a pending ask, action or wait for a plan outside scalar replay; a second crash for the retry | `recovery/full/frame_counters.rs` and `complete_scalar.rs`: input plans and ask plans replay through the engine, with the summary path as fallback; summary frames take the parallel limit from the plan and the executed count the journal proves |

`missing_step_successor` still refuses a durable success at the recovered program counter when the journal does not end at that completion or the step's successor is conditional.

The executed count restored on the summary path uses first-attempt action tickets: the sequence number at dispatch, one more at completion (including a delayed retry that reused that sequence), and one more for a pending or just-resolved ask or timed wait in a plan without parallel branches. Pure steps charged after the last ticket leave no durable count, so there it is a lower bound. An exact count for every plan needs either engine replay for the remaining plan kinds or a durable counter, which would change the journal format.

At `d8b44c37b`, `handler_action_ask` could not recover at length 15 after its ask was answered. Summary replay could not cross the earlier action. Scalar replay now checks the recorded dispatch and completion when a later step succeeds in an eligible plan with an unused error handler. The driver restores the external value and taint from the checked completion. The journal format is unchanged.

`commit_boundary_census_handler_action_ask_recovers_at_every_boundary` compares full journals and checks the recovered frame before continuation. `commit_boundary_census_handler_receipts_are_verified` exercises malformed receipts. `commit_boundary_census_retry_action_ask_resumes_after_answer` checks the same cut on the summary path after a delayed retry. A storage regression checks that a later slot write cannot replace the action result used during replay. These cases do not establish recovery across every suspension kind on the summary path.

`PO-VERUS-018` proves classification over assumed specifications, and the bounded models stop at scalar-replay workflows, so neither could see these defects.
