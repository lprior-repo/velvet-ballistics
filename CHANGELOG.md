# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.1.0 (unreleased)

This is the release candidate for the initial V1 workflow engine. The first candidate was
prepared on 2026-12-15. The storage contract is still pre-stable.

### Added

- Compile YAML workflows to numeric IR with source maps, bounded expression stacks and checks for control flow, references, schema and taint. Try the [example workflows](examples/README.md).
- Run a checked Velvet Flow file on the same runtime and journal with `run-flow`. It covers `pass`, `choice` and `succeed` nodes. See [Running a Flow](docs/flow-runtime.md).
- Execute validated workflows in a synchronous, shard-owned interpreter with frame pools, slot budgets, native action dispatch and a bounded trace ring.
- Persist journal events and snapshots in Fjall with integrity checks and recover interrupted runs. Use the CLI to validate, verify or compare workflows, or communicate over Unix domain sockets.
- Set optional per-shard budgets through `Runtime::set_shard_aggregate_capacity`, `Shard::set_aggregate_capacity` or `ShardConfig::build_with_aggregate_capacity`. Inspect reservations with `Runtime::shard_status`.
- Replay seeded queue, timer, admission, retry and workflow histories with [deterministic simulation tests](docs/deterministic-simulation.md). Storage tests exercise process crashes, interrupted recovery and torn journal writes. Rust tests replay bounded TLA+ transitions. Mutation checks exercise failure detection in Rust and Verus.
- Include cross-crate regression tests, benchmark harnesses and fuzz targets for parsers, decoders and IR validation.
- Add public project policies, a [release checklist](RELEASE_CHECKLIST.md) and a dry-run audit for internal tracking and evidence files.
- Run workflows with parallel `for_each` through the server. A restart between two loops goes on where the run stood.
- Set a run aside at startup when it cannot be recovered, and name the reason, instead of refusing to start the server.

### Changed

- Action tickets and cost units are counted for every pass of a loop, up to 100,000 for a run. **A tenant quota that was set for the old count can refuse a workflow with loops: check your quotas.** A run that really issues more than 100,000 attempts is stopped.
- The idempotency key of an action holds its step. A key of an older release stays valid for the call that it was made for.
- A secret joined with a random or time-dependent value stays secret.
- Plans that were submitted as parts are refused when a lane writes a slot of its parent, reads the result of its own join, or counts on the counter of a loop around it. The compiler never makes such a plan.
- **Do not go back to an older build while runs of this one are open.** The older build refuses the history of a run that has passed a timed wait or a timed question, and of a run that retried an action in one pass of a loop and went on to the next pass. It sets such a run aside.
- Every pass of a loop starts an action at attempt 1 with all its attempts. Runs of an older build that go on counting stay readable.
- A history ends before it is longer than a start can read (65,535 rows). A live run above 64,491 rows is failed with `HistoryFull` at its next work, also one of an older database, and a run above 65,532 rows is set aside.
- The journal refuses a row that would leave a hole in the history of a run.
- A startup reads only the last rows of a finished run, so its time does not grow with the length of old histories.
- A shutdown that could not write everything ends with an error instead of success.

### Compatibility

- The V1 wire contract retains storage schema version `1`. Public error and journal timestamp fields now use `vb_core::UtcTimestamp` in place of Chrono's `DateTime<Utc>`. Update Rust callers that construct those values. The `time` crate uses `large-dates`, and the legacy UTC string representation in Serde remains unchanged.
- Rust callers constructing `ShardStatus` directly must supply the new `active_usage` and `aggregate_capacity` fields. Fresh shards have no additional aggregate ceiling. Reapply configured limits before recovery. A configured shard refuses admissions without budgets.

### Fixed

- `replay` reads runs with text, list or record inputs. `retry --from-start` keeps a run time limit that was shorter than the plan allows.
- Upgrade Fjall to 3.1.13 to prevent a shutdown hang observed during the two-crash recovery campaign. Its worker pool can now close without blocking on a full channel.
- Reject a stale journal batch if another writer committed any of its event keys after staging. Queue flushes now share the journal writer lock with direct appends. Existing records and their serialized format are unchanged.
- Validate the full open-gate batch before publishing a recovered run. Preserve the journal cursor and suppress the successful submission trace on refused admission.
- Tighten IPC frame bounds, HTTP body deadlines, journal key and receipt checks, CLI input handling and compiler validation.
- Remove host-specific Cargo configuration and refresh the locked versions of `spin` and `pin-project-lite`.
- One transient failure in a pass of a loop does not take a retry away from the later passes.
- The failure of an action and the start of its handler are written together, so a crash between them cannot lose the run.
- A run near the row limit cannot stop the server from starting.
- A failed run with a retry checkpoint is reported as failed, not as running.
- A run whose action failed for the last time goes on with its handler when the server dies before the handler starts, or dies again after it has started.
- A run of a tenant with a retry timer or an operator retry is recovered.
- A run goes on after the registered call that waited at a restart was reconciled. Its next registered call used to be refused for ever.
- A workflow that needs more steps than the fixed step cap is not stopped after its effects are done.
- A clock that is set back does not make a delayed retry wait longer.
- An artifact is found by workflow, policy and contracts, newest first, also in a store with more than 65,536 artifacts.

### Licensing

- The project is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
- The standalone `vb_http` crate includes [third-party notices](crates/vb_http/THIRD-PARTY-NOTICES.md) and the [CDLA-Permissive-2.0 terms](crates/vb_http/LICENSE-CDLA-Permissive-2.0) for the trusted root data in `webpki-roots` 1.0.12. Make the terms available when redistributing that data, including in binaries.
