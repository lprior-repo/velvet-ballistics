# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

### Changed

### Fixed

## [0.1.0] - 2026-12-15

This is the release candidate for the initial V1 workflow engine. The date
records candidate preparation. The storage contract is still pre-stable.

### Added

- Compile YAML workflows to numeric IR with source maps, bounded expression stacks and checks for control flow, references, schema and taint. Try the [example workflows](examples/README.md).
- Execute validated workflows in a synchronous, shard-owned interpreter with frame pools, slot budgets, native action dispatch and a bounded trace ring.
- Persist journal events and snapshots in Fjall with integrity checks and recover interrupted runs. Use the CLI to validate, verify or compare workflows, or communicate over Unix domain sockets.
- Set optional per-shard budgets through `Runtime::set_shard_aggregate_capacity`, `Shard::set_aggregate_capacity` or `ShardConfig::build_with_aggregate_capacity`. Inspect reservations with `Runtime::shard_status`.
- Replay seeded queue, timer, admission, retry and workflow histories with [deterministic simulation tests](docs/deterministic-simulation.md). Storage tests exercise process crashes, interrupted recovery and torn journal writes. Rust tests replay bounded TLA+ transitions. Mutation checks exercise failure detection in Rust and Verus.
- Include cross-crate regression tests, benchmark harnesses and fuzz targets for parsers, decoders and IR validation.
- Add public project policies, a [release checklist](RELEASE_CHECKLIST.md) and a dry-run audit for internal tracking and evidence files.

### Compatibility

- The V1 wire contract retains storage schema version `1`. Public error and journal timestamp fields now use `vb_core::UtcTimestamp` in place of Chrono's `DateTime<Utc>`. Update Rust callers that construct those values. The `time` crate uses `large-dates`, and the legacy UTC string representation in Serde remains unchanged.
- Rust callers constructing `ShardStatus` directly must supply the new `active_usage` and `aggregate_capacity` fields. Fresh shards have no additional aggregate ceiling. Reapply configured limits before recovery. A configured shard refuses admissions without budgets.

### Fixed

- Upgrade Fjall to 3.1.13 to prevent a shutdown hang observed during the two-crash recovery campaign. Its worker pool can now close without blocking on a full channel.
- Reject a stale journal batch if another writer committed any of its event keys after staging. Queue flushes now share the journal writer lock with direct appends. Existing records and their serialized format are unchanged.
- Validate the full open-gate batch before publishing a recovered run. Preserve the journal cursor and suppress the successful submission trace on refused admission.
- Tighten IPC frame bounds, HTTP body deadlines, journal key and receipt checks, CLI input handling and compiler validation.
- Remove host-specific Cargo configuration and refresh the locked versions of `spin` and `pin-project-lite`.

### Licensing

- The project is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
- The standalone `vb_http` crate includes [third-party notices](crates/vb_http/THIRD-PARTY-NOTICES.md) and the [CDLA-Permissive-2.0 terms](crates/vb_http/LICENSE-CDLA-Permissive-2.0) for the trusted root data in `webpki-roots` 1.0.12. Make the terms available when redistributing that data, including in binaries.

[Unreleased]: https://github.com/lprior-repo/velvet-ballistics/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/lprior-repo/velvet-ballistics/releases/tag/v0.1.0
