# RV7: independent review of the checkpoint work, steps 1 to 3 (land/R 142dab9e7 against c2113cecf), 28 December
**Verdict.** Point 1: no history found for which the live recovery answers differently from c2113cecf. Point 5: nothing of the image is reachable from production.
From these two points nothing speaks against landing. F1 and F2 must be fixed before step 4 lets a start use an image. The review was cut short at the lead's
request: points 4 and 6 and parts of 2 and 3 are open, see the last section.

## Findings
### F1. SERIOUS before step 4, dormant today: a recovery from an image resumes a run that all rows refuse
- crates/vb_runtime/src/runtime/recovery_product.rs, `product_from_rows`: `prefix.timer_rows_replayed = replayed.is_some() || ..`. `replayed` is `Some(Err(..))` when the replay
  refused a row, so the refusal counts as "replayed". `retry_timer_recovery_product` then returns the product of an open retry timer before anyone reads that error.
- Scenario: an image, then damaged rows, and the journal ends while a delayed retry waits. The replay of all rows refuses, the image resumes from the checkpoint in the timer.
- Evidence: a probe over 24 plans, 4 seeds each, first image of the run, one row behind it changed in one byte, asked at each retry timer through `recover_product_from_image`:
  1,887 of 4,190 questions were resumed from the image and refused by all rows (wrong slot capture, wrong output receipt, wrong digest of an action result, foreign
  ticket, gap in the row numbers); 1,632 gave the same answer, 671 were refused by both.
- It breaks the design's rule that an image is ignored if "the rows behind it do not replay from it". The promise test does not see it: it uses undamaged rows only.
- Fix: read the refusal first (`if let Some(Err(refusal)) = &replayed { return Err(..) }`) and run the promise test on damaged rows too.
### F2. SERIOUS before step 4, dormant today: `recover_product_from_image` compares the image with itself
- recovery_fold.rs, `recover_product_from_image`: `run_knowledge(run, &image.head)` takes admission and workflow from the image, and `from_image` then compares the image with that. `ImageRefusal::Plan`
  can never come from this path. The existing test gets `Plan` only because it calls `from_image` with the knowledge of another story.
- Evidence: two servers, same run number and plan, tenants 1 and 2. The image of the first, given to the second, is accepted: tenant 1 and origin 1000 where the journal says tenant 2
  and origin 5000. The digests of the rows differ, but nothing compares them: `RunImage::covers()` has no caller outside the tests.
- Fix: take the head from the journal, and make the digest over the covered rows a parameter of the function, so that no caller can forget it.
### F3. MINOR, dormant: the parts of an image are not compared with each other
- 1,088 images with a good digest, each with one part (`replay`, `rows`, `last` or `head`) taken from another pause of the same run: all accepted. In 783 the recovery differed from the one from all rows.
  Only a bug in the writer or a forger can make one, a torn write cannot. `image.last`, `rows.counts.last_seq`, `replay.last_seq` and `head.read.last` should be equal, and so should the runs.
### F4. MINOR: `original.rs` at the root of the repository is a stray copy of a piece of `impl Shard`, brought in by the merge 5e7dde0ac. Nothing uses it. Delete it before landing.
### F5. MINOR, by reading only: the test for RULES_VERSION does not hash all files that matter
- `a_change_of_the_replay_is_reviewed_for_changed_rules` hashes the directory `complete_scalar/` but not `complete_scalar.rs`, where `keeps_position` lives, which the driver and two readers use.
  Also missing: recovery/accounting.rs, recovery/full.rs, runtime/recovery_product.rs, vb_storage recovery/hydrate_support.rs, and frame, value store and expressions of vb_core. I planted no change there.

## Point 1: what was compared
- c2113cecf was built from an export, with the seam of 5a8b1ab4e (`recover_product_from`) added and nothing else in production code. Both builds drove the same random histories
  and answered the same questions; compared were the full text of each refusal and a hash of the whole product, and `current_run_attempt`.
- 504 histories, 18,218 rows, longest 122: the nine recorded plans and 15 new ones (loop in loop, group in a loop, delayed retry in a group beside a wait, handled retry in a loop, two delayed
  retries, collect in a loop, two collects, reduce with an action, lanes with a delayed retry, choose, two questions, a step that breaks, a secret number, an owned secret list), with random failures,
  answers, expiries, bound gates, cancel, kill, operator retries, restarts in between, and one of two tenants or none. The live rows were the same in both builds.
- 142,325 answers, 0 differences: 18,755 cuts, 21,168 histories turned into older row forms (no tickets, no budget, no origin, no deadlines, no tenant), 102,400 with one to three damages (dropped, doubled,
  moved, a byte changed, another run's number, rows or a tail of another history, invented rows). 9,776 of them were resumable, 36,340 not resumable, the others refused.
- Run of release 85a7bfbaa (repeat_30000), under the policy that a start uses: 4,014 answers, 0 differences, 590 of them resumed. The other stored run of that release (lanes) is refused by both, with the same reason.
- One run of 63,849 rows: same product in both builds, also for half and an eighth of it; at a quarter both refuse with the same reason.
- Read side by side: driver and action retry, retry timer, operator retry, waits and questions, origin, counts, gates. One check is gone (`seq_in_seed_range` for an open event wait). The loader makes it moot.
- **Weak spots.** I did not show that this comparison detects a planted bug: the build did not get a slot. In 35 histories the operator retry was refused by both builds (`execution_accounting_unproven`),
  so those tell nothing about a second attempt; 586 resumable cuts do stand in a second or later attempt.
## Point 5: checked by searching all crates and fuzz
- `RunImage`, `RecoveryFold`, `image_of_rows`, `recover_product_from_image`, `RunReplay` and `recovery::image` are used only by their own files, the tests and the fuzz target. No keyspace, no write, no switch.
- The production path calls `product_from_rows(.., None)` (recovery_product.rs:223), so `SeedSource::Beside` is never built there and F1 cannot happen. `velvet_ballistics`, `vb_http` and `vb_ipc` have no change.
- The two functions are `pub`, so a crate could call them today. `pub(crate)` until step 4 would be safer; the fuzz target only needs `load`, `store` and `seal`.
## Point 2, in part
- 63,849 rows, unoptimised build, two or three runs on a busy machine: old 0.37 to 0.53 s, new 0.49 to 1.25 s. From 32,000 to 64,000 rows the new time grows by 1.8 to 3 times: noisy, no clear sign of a
  quadratic reader. Peak memory 88.4 MB old, 90.3 MB new. By reading: every reader keeps state by step, action, gate or collect, not by row. The timer keeps at most three rows.
## Point 3, in part
- Promise on random histories (24 plans, one seed, up to 4 damaged and 5 older forms each): no continuation differed from the fold that never stopped, and none of the live pauses lacked an image.
- In 2 of these cases the fold accepted what all rows refuse or judge otherwise, both at a retry timer and without an image there. This led to F1.
- Field by field: the driver fields that are not stored are empty at a pause or set again by `pass_admission`.

## Not checked
- Point 4: none of the six planted bugs was run. Point 6: I read three of the ten proof files (open schedule, pending ticket, replay pause). They speak about whole histories, not only about the body.
  PO-VERUS-118 does so through a state machine written in the proof file, which nothing ties to the driver. I ran no Verus and did not check that all callers are pinned.
- A second differential run of 840 histories was stopped unfinished, so it counts for nothing. Decisions about unbound gates, and two runs in one server, were not tried.
- Size of the images of long runs and the time of the fold on them. None of the author's tests was run again. No clippy, fmt or scripts.
- Worktree restored, nothing committed. Harness: /home/claude/rv7.rs, rv7_promise.rs, rv7_probe.rs, rv7_long.rs, rv7plans/, old tree in /home/claude/rv7old.
