#![forbid(unsafe_code)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::doc_markdown)]
#![allow(clippy::return_self_not_must_use)]
#![allow(clippy::comparison_chain)]

#[cfg(test)]
#[macro_use]
mod test_assertions;

#[cfg(kani)]
pub use recovery::hydrate::snapshot_checks;
#[cfg(kani)]
#[path = "verification/kani/wire_decisions.rs"]
mod wire_decisions;
#[cfg(kani)]
#[path = "verification/kani/frame_decisions.rs"]
mod frame_decisions;

mod owned_writer;
pub use owned_writer::{
    MAX_OWNED_WRITERS, OwnedWriterError, OwnedWriterLease, OwnedWriterQuarantine,
};

pub mod admission;
pub mod artifacts;
pub mod batch;
pub mod binary;
pub mod blobs;
pub mod codec;
#[cfg(all(test, miri))]
pub mod codec_miri_tests;
pub mod compat;
pub mod constants;
pub mod continuation_carrier;
pub use continuation_carrier::{
    BoundedContinuationRecord, CarrierError, CarrierUsage, ComponentAllowance,
    ContinuationCarrierBudget, ContinuationCarrierHeader, OwnedContinuationCarrier,
    OwnedContinuationCarrierView, decode_owned_continuation, encode_owned_continuation,
};
mod admission_layout;
mod decode_path;
mod digest_binding;
mod disk;
pub mod error;
mod event_parity;
mod event_route;
pub mod events;
pub mod executor;
pub mod headers;
mod index_identity;
mod index_records;
pub mod indexes;
mod input_projection;
pub mod inputs;
pub mod journal;
#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_codec.rs"]
pub mod kani_codec;
mod magic_owner;
mod pack_list;
mod payload_bound;
mod policy_owner;
mod receipt_guard;
mod register_policy;
pub mod retry_timer;
mod row_binding;
mod stage_limit;
mod submission_policy;
mod ticket_guard;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_record_magic.rs"]
pub mod kani_record_magic;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_record_schema.rs"]
pub mod kani_record_schema;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_record_kind.rs"]
pub mod kani_record_kind;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_record_payload_len.rs"]
pub mod kani_record_payload_len;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_record_crc.rs"]
pub mod kani_record_crc;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_digest_checks_vb_2bzz.rs"]
pub mod kani_digest_checks_vb_2bzz;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_hydrate_proofs.rs"]
pub mod kani_hydrate_proofs;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_admission.rs"]
pub mod kani_admission;

#[cfg(all(kani, feature = "legacy-kani"))]
#[path = "verification/kani/kani_postcard_envelope_wire.rs"]
pub mod kani_postcard_envelope_wire;

#[cfg(all(kani, feature = "kani-typed-partitioned-ids"))]
#[path = "verification/kani/kani_typed_partitioned_ids.rs"]
pub mod kani_typed_partitioned_ids;

#[cfg(all(kani, feature = "kani-vb-u8gi-decode-taxonomy"))]
#[path = "verification/kani/kani_vb_u8gi_storage_decode_order.rs"]
pub mod kani_vb_u8gi_storage_decode_order;

#[cfg(all(kani, feature = "kani-vb-u8gi-decode-taxonomy"))]
#[path = "verification/kani/kani_vb_u8gi_storage_numeric_fields.rs"]
pub mod kani_vb_u8gi_storage_numeric_fields;

#[cfg(all(kani, feature = "kani-vb-u8gi-decode-taxonomy"))]
#[path = "verification/kani/kani_vb_u8gi_storage_payload_bounds.rs"]
pub mod kani_vb_u8gi_storage_payload_bounds;

#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps001.rs"]
pub mod kani_vb_vzcuf_ps001;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps002.rs"]
pub mod kani_vb_vzcuf_ps002;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps003.rs"]
pub mod kani_vb_vzcuf_ps003;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps004.rs"]
pub mod kani_vb_vzcuf_ps004;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps005.rs"]
pub mod kani_vb_vzcuf_ps005;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps006.rs"]
pub mod kani_vb_vzcuf_ps006;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps007.rs"]
pub mod kani_vb_vzcuf_ps007;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps008.rs"]
pub mod kani_vb_vzcuf_ps008;
#[cfg(all(kani, feature = "kani-vb-vzcuf"))]
#[path = "verification/kani/kani_vb_vzcuf_ps009.rs"]
pub mod kani_vb_vzcuf_ps009;

#[cfg(kani)]
#[path = "verification/kani/kani_vbjpq733_proofs.rs"]
pub mod kani_vbjpq733_proofs;

pub mod keys;
pub mod preview;
pub mod process_lock;
mod public_api;

#[cfg(test)]
#[path = "po010_proptests.rs"]
mod proptests;

#[cfg(test)]
#[path = "proptest_storage.rs"]
mod proptest_storage;

#[cfg(test)]
#[path = "proptests.rs"]
mod proptest_integration;

#[cfg(test)]
#[path = "error_tests.rs"]
mod error_tests;

#[cfg(test)]
#[path = "error_code_tests.rs"]
mod error_code_tests;

#[cfg(test)]
#[path = "edge_case_tests.rs"]
mod edge_case_tests;

#[cfg(test)]
#[path = "type_tests.rs"]
mod type_tests;

#[cfg(test)]
#[path = "index_tests.rs"]
mod index_tests;

#[cfg(test)]
#[path = "index_maintenance_tests.rs"]
mod index_maintenance_tests;

#[cfg(test)]
#[path = "artifact_tests.rs"]
mod artifact_tests;

#[cfg(test)]
#[path = "blob_tests.rs"]
mod blob_tests;

#[cfg(test)]
#[path = "header_tests.rs"]
mod header_tests;

#[cfg(test)]
#[path = "hydrate_tests.rs"]
mod hydrate_tests;

#[cfg(test)]
#[path = "process_lock_tests.rs"]
mod process_lock_tests;

#[cfg(test)]
#[path = "record_tests.rs"]
mod record_tests;

#[cfg(test)]
#[path = "recover_tests.rs"]
mod recover_tests;

#[cfg(test)]
#[path = "recovery_type_tests.rs"]
mod recovery_type_tests;

#[cfg(test)]
#[path = "disk_tests.rs"]
mod disk_tests;
#[cfg(test)]
#[path = "replay_core_tests.rs"]
mod replay_core_tests;

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod snapshot_tests;

pub mod queue;
pub mod records;
pub mod recovery;
#[cfg(test)]
mod security_tests;
pub mod slot_extra;
pub mod snapshots;
mod status_byte;
#[cfg(test)]
mod test_checks;
#[cfg(test)]
mod tests;
pub mod trimming;
pub mod types;
#[cfg(test)]
mod vb_2bok_durability_gate_tests;

pub use public_api::*;

pub use constants::*;
pub use error::{JournalError, JournalFault, KeyDecodeError};
pub use events::{DurableActionOutcome, JournalEvent};
pub use records::{
    BlobRecord, CompiledIrRecord, IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord,
    RecordKind, RunHeaderRecord, WorkflowSourceRecord,
};
pub use recovery::{ActionReplayTracker, RunSnapshot};
pub use slot_extra::{
    DecodedSlotWrittenExtra, SLOT_WRITTEN_EXTRA_PREFIX, SlotWrittenExtraEnvelope,
    SlotWrittenExtraError, decode_slot_written_extra, encode_slot_written_extra,
};
pub use types::*;

pub use journal::incident::{
    IncidentAnalysis, SideEffect, SideEffectCertainty, analyze_incident_events, build_repair_hints,
    derive_lifecycle_state_from_events, event_to_lifecycle, latest_lifecycle_event,
    lifecycle_state_to_inspect_status,
};
pub use journal::{EventReplayLimit, FjallJournal, ReadOnlyJournal};

pub use batch::JournalWriteBatch;

pub use queue::JournalWriterQueue;

#[cfg(any(test, feature = "test-util"))]
pub use disk::lose_power;

pub use types::JournalWriterFlushReport;

pub use trimming::{
    TrimBlocker, TrimDiagnostic, TrimEligibility, TrimError, TrimPolicy, TrimResult, TrimStatus,
    TrimmedRunResult,
};

pub use codec::{
    decode_journal_event, decode_record, decode_record_header, encode_record, encode_record_header,
    validate_journal_event_record_kind, verify_digest_match,
};

pub use admission::{
    AcceptedArtifact, VerificationProof, VerificationWarning, admit_compiled_artifact,
    submit_artifact, submit_artifact_with_contracts,
};

pub use inputs::{
    ExecutorCatalogSubmissionContext, OwnedInputError, OwnedRunInputsRecordV1, RetainedRunInputs,
    RunInputBinding, RunInputsRecord, RunPolicyPin, RunSubmission,
};
