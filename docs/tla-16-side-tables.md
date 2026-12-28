# Group 16: journal side tables

Three measured bindings, four explained exclusions. No production changes.

* `HeaderCommit.CommitRunHeader`: one run, absent or one of two header versions.
  Validate the key under the write lock before the strict batch commits. For
  every replacement or zero-run refusal compare the point read, then close and
  reopen and compare the whole header scan. This is not a power-loss test.
* `BlobCustody.ChangeBlob`: `Put` checks the digest before insert. `Trim` checks
  existence before removal. Replay checks the result (including the missing
  digest), target bytes and an unrelated digest. Sequential visibility only.
  Doctor uses a standalone probe. `trim_blob` has **no run-reference guard**:
  inserting a valid digest then trimming it succeeds without consulting runs.
  No production caller with a referenced digest identified. Reference safety
  outside that domain remains open, not simulated by a fictitious guard.
* Direct `put_status_index` and `put_workflow_index` are test callers only
  (`digests_snapshots_headers_and_indexes.rs`), unlike submission batch writes.
  `replay_journal` is a forwarding API exercised by
  `replay_journal_wrapper_uses_recovery_replay`, not the CLI helper.
  `encode_key_into` fills caller-owned bytes only (key dispatch tests).

TLC with the checked-in configs and runtime gate settings: HeaderCommit 31/10
and BlobCustody 22/7 generated/distinct states. Both fixtures matched (9+6
edges). Six invariant mutants detected: lost publication, destructive refusal,
lost insert, forged acceptance, retained row and missing-row success. Three
archive-only Rust controls failed on the expected edges: skip header commit
(0→1 absent), omit digest verification (forgery accepted), skip removal
(present after trim). Isolated instrumented storage tests at `8e7d31ec3`
entered header put 15, blob put 13 and trim 2 times. Prior ledger entries
retained from `68f2b6d63`, not remeasured.

Formatting and census passed. Full gates pending at this milestone.
