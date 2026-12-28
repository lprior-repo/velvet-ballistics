# CP2: checkpoints, build steps 1 to 3. Branch fix/CP

## Commits that end a step
- Step 1 (driver without lookahead): **51d35ca9d**. Before it 5a8b1ab4e (recording of the old answers, one seam `recover_product_from(rows)`).
- Step 2 (readers are folds): **d5381021e**.
- Step 3 (image format): **a15823ac3**. It contains the merge of land/Q.

## Step 1
- Three looks ahead are now states of the driver: `OpenFailure` (an undecided action failure; holds the facts of the timer row and at most two rows), `owed_outcome` (a last failure must
  fail the run or start its handler) and `unproven_checkpoint` (vb_storage recovery/complete_scalar/action_retry.rs, driver.rs, driver/rewind.rs).
- Kernel retry_rows.rs, proof verification/verus/retry_rows.rs, PO-VERUS-110, 31 verified: a row by row reader decides on the same row as a reader that sees all rows; a run waits for a timer
  exactly when the timer is the last row; a journal cut inside a retry never counts as given up. Two bugs in the body and one in a caller planted by hand, all refused.
- `timer|replay alone` is gone from GAPS in checkpoint_differential.

## How "nothing changed" is shown
`recovery_answers_every_cut_and_every_damage_as_recorded` (vb_runtime lib): 19 histories (nine plans, a together with a secret input, operator retry of three plans, gates, cancel, kill), every cut, and each row
dropped, doubled, swapped or changed in a byte, with and without new numbers. Whole recovery and driver alone. The deep form (VB_DEEP=1, 64,421 answers, 173 kinds of refusal) was recorded on the old code
and compared after step 1: whole recovery differs in 0 answers; the driver alone in 37, all "incomplete delayed retry resolution" => accepted, for a history that ends in an open retry timer. This is the wanted change.

## Step 2
- `RunRows` (vb_runtime runtime/recovery_product/run_rows.rs) holds every reader and sees each row once: accounting (bytes, attempts, issued, tenant, token), abi, collect, two gate ledgers, waits, questions and deadlines,
  pending tickets, two charge ledgers, run attempts, immediate retry, retry timer, operator retries, counts. In front of it `RowsRead`, `AdmissionRows`, `BudgetOriginRows`, `RunEnding`, which are read before the artifact is known.
- **One commit, not one per reader** (against the brief): they share `RunFacts` and their call sites, so single commits would not have compiled.
- The old functions left production. They live on as the second implementation in runtime_tests/old_readers.rs: `each_reader_agrees_with_the_function_that_it_replaced` compares them on every cut and damage of the
  19 histories and on 1,500 histories thrown together for each.
- Deep recording against the old code: whole recovery differs in 0 of 64,421 answers. It caught nothing; a unit test did: my pending tickets took the run from the first row instead of the run asked for. Fixed.
- Proofs: PO-VERUS-111 run_ending, 112 sole_admission, 113 retry_decision, 114 pending_ticket, 115 open_schedule, 116 retry_timer_rows, 117 handler_start. One bug in each body and one in each caller planted by hand, all refused.
- The summary path (`RecoveryFrameSeedBuilder`, `SuspensionReceipts`) still reads all rows. It serves histories that the driver does not follow, and those get no image.

## Step 3
- Format: vb_runtime recovery/image.rs: magic VBRI, FORMAT 1, RULES_VERSION 1, length (at most 1 MiB), postcard body, blake3 digest. `RunImage` (runtime/recovery_product/run_image.rs) holds the readers, the replay
  (vb_storage driver/image.rs) and a digest of the rows that it covers. Anything wrong gives an `ImageRefusal` with its reason, never a panic.
- An image is only taken at a pause (kernel driver/pause.rs `may_store`): no undecided failure, no owed outcome, no unproven checkpoint.
- The promise: `continue(load(store(fold(0..S))), S..T) == fold(0..T)` for 19 histories and all S <= T: same recovery command and same next image. A second test starts a server from an image and one from all rows and compares them tick by tick.
- What the promise test found: the fold answered for histories that end in an undecided failure and for finished runs, where all rows say something else; and an image was taken for another plan. Now the fold refuses the first two
  ("only all rows can tell") and `ImageRefusal::Plan` the third.
- Golden bytes: tests/fixtures/checkpoint/images.txt (4 images, 683 to 1,562 bytes). A change of the replay sources fails `a_change_of_the_replay_is_reviewed_for_changed_rules` until somebody has decided on RULES_VERSION.
- Fuzz: fuzz_lib::fuzz_recovery_image, target recovery_image. known_inputs flips every bit and makes every cut of the 4 images behind a good digest. The target itself ran under libFuzzer for 301 s: 19,136,496 runs, no crash
  (release build, no address sanitizer, cargo-fuzz is not installed).
- Proofs: PO-VERUS-118 replay_pause, 119 image_envelope. One bug in each body and caller planted by hand, all refused.
- Production uses nothing of this. `Runtime::image_of_rows` and `Runtime::recover_product_from_image` are public only for the tests and the next steps.

## Merge of land/Q (5e7dde0ac, at b63fea7c0; land/Q has moved on since)
Q's checkpoint_place kernel now judges the operator retries in my stored reader too (`RetriedRows::checkpoint_record`, pinned, one planted caller bug refused). action_calls_model.rs is Q's. No recorded answer changed.

## Shared files edited
scripts/check-verus-production-binding.sh, scripts/check-queue-verus-mutants.sh, contracts/proof_obligations.yaml, fuzz/Cargo.toml, fuzz/src/lib.rs, fuzz/tests/known_inputs.rs, workspace_tests/tests/checkpoint_workflow_fixtures.rs (9 => 10 plans),
verification/verus/callers/{run_attempt,budget_origin,issued_actions,succession,recovered_attempt,reschedule_kernel,step_charge,checkpoint_place}.rs.

## For the lead
- check-test-integrity.sh names two moves (your reviewed rows were not checked by me against this branch): five tests of full_wait_schedule.rs moved with their function to suspension_rows.rs, and attempts.rs calls `validate(..)` instead of
  `RunAttemptAuthority::validate(..)` with the same expected values.
- check-source-length.sh was red before and is red now. immediate_retry.rs is split (274 lines). Still over 300, and over it before me: recovery_product.rs, frame_counters.rs, owned_for_each.rs, complete_scalar.rs, action_wait.rs.
- To decide in step 6: the digest of the rows is chained over rows encoded again, not over the stored bytes that the design names. An image in an open retry timer holds the checkpoint of the timer, which makes it the largest.
- The checkpoint without a next attempt at the end of a journal is handled in `RetriedRows::push`, without a kernel of its own.

## Merge of land/R and fix/LA (63f845490, then the census commit and LA's last commit)
- A call starts at attempt 1: `ActionAttempts` lets a ticket set the count, the driver knows the last call of each step (`is_next_call`), and an image stores it (`action_calls`). RULES_VERSION is 2. LA's marking of handled failures
  works on the summary path, so the folds needed nothing for the second change.
- The 64,421 answers, recorded again (VB_DEEP=1) and every difference explained:
  - Old histories read by the new code: 15 answers differ, all in the plan `handler`, all "recovered" before and after. With only `mark_handled_failures` switched off the file is byte for byte the old one, so LA's second change is the
    whole cause. LA's first change alters no answer about an old history: runs that go on counting stay readable.
  - New histories: 17 of 19 have the same rows. gates_in_loop (59 => 64 rows) and serial_loop (51 => 56) differ, because their second pass now has its own first attempt and its own retry: LA's first change.
- New test `a_run_of_the_older_release_is_stored_and_goes_on_the_same`: the rows that the older release wrote for those two plans (fixtures older_*.txt), stored at every pause and continued, against a recovery from all rows.
- Census: nine rows. Folds and driver are `unmeasured` under RetryAttemptRecovery or RecoveryCuts. recovery_fold.rs, run_image.rs and driver/image.rs are `uncovered`: no command of the server reaches them before step 6.

## Where to go on: steps 4 to 6 are NOT begun (no branch fix/CP4, there is no code for it)
1. Step 4. Keyspace `run_checkpoint`: constants.rs, journal/core/open.rs (`declared_keyspaces`, 12 now), keys/. `RunSnapshot` (snapshots.rs) shows the pattern, but its errors must not be copied: a bad image is never an error.
   Tests that count keyspaces: workspace_tests fjall_keyspace_manifest_tests. Keep the two newest; delete them in the batch that ends the run. Torn writes at every crash cut; a store with an unknown keyspace opened by the old binary.
2. Step 5. `RecoveryFold::push` and `RecoveryFold::image` are what the worker calls; `RunKnowledge` is what it must keep for a run. To measure first: time per 256 rows, time of one image, restart at 1,000, 10,000 and 60,000 rows.
   Then decide on the digest: `RowsDigest` encodes each row again, the design wants the stored bytes.
3. Step 6. `Runtime::recover_product_from_image` checks run, plan and digest and refuses by name; what is missing is choosing among images, falling back, shadow mode, and the registration of specs/tla/RunCheckpoint. The three
   `uncovered` census rows become bound there.
Tools: VB_ROWS_OUT and VB_ROWS_IN=<folder> write and read the histories of the recording, VB_RECORD=<file> its answers, VB_DEEP=1 for all damages, VB_WRITE_FIXTURES=1 the golden images.
