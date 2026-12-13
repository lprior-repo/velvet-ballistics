#![forbid(unsafe_code)]

//! Deep storage and crash-recovery property-test suite.
//!
//! Verifies four core `vb_storage` invariants using `proptest`:
//!
//! 1. Key encoding order preservation: `RunId` / `EventSeq` encoded byte keys
//!    preserve strict lexicographical order across `run_event_key`,
//!    `run_snapshot_key`, and `run_header_key`, roundtrip cleanly through
//!    `decode_storage_key` / `decode_run_event_key`, and reject sentinel values.
//! 2. Codec exact roundtrip: `JournalEvent` (across diverse variants and
//!    payloads) and `RunSnapshot` encode/decode with exact field and envelope
//!    fidelity.
//! 3. Adversarial corruption rejection: single-bit flips at arbitrary byte and
//!    bit offsets, strict truncations at arbitrary byte lengths, and trailing
//!    garbage bytes on encoded `JournalEvent` and `RunSnapshot` records always
//!    return `Err`, never panic, and never silently decode.
//! 4. Snapshot-at-arbitrary-cut-point `k` + tail recovery equivalence on Fjall:
//!    persisting a `RunSnapshot` at any valid cut point `k` of a multi-event
//!    run, reopening the Fjall database, and recovering via snapshot + tail
//!    produces the exact same `RecoveryFrameSeed` (and typed
//!    `RecoveryFrameSeedProduct`) as full-journal recovery.

#[path = "proptest_storage_recovery_laws/adversarial_rejection_laws.rs"]
mod adversarial_rejection_laws;
#[path = "proptest_storage_recovery_laws/codec_roundtrip_laws.rs"]
mod codec_roundtrip_laws;
#[path = "proptest_storage_recovery_laws/key_order_laws.rs"]
mod key_order_laws;
#[path = "proptest_storage_recovery_laws/snapshot_cut_point_laws.rs"]
mod snapshot_cut_point_laws;
#[path = "proptest_storage_recovery_laws/strategies.rs"]
mod strategies;
