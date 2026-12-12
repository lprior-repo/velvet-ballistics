#![forbid(unsafe_code)]
#![allow(dead_code)]

use vstd::prelude::*;

#[path = "production_inner/admission_artifact_production.rs"]
pub mod prod;

verus! {

pub use prod::{
    artifact_digest_bound,
    digest_eq,
    proof_matches_prepared_shape,
    AcceptedArtifact,
    ActionId,
    ActionPack,
    ArtifactEvidence,
    ArtifactVerificationEvidence,
    AssumptionId,
    ObligationClosure,
    ObligationKind,
    PackedArtifactEvidence,
    RuntimePolicy,
    VerificationLedgerEntry,
    VerificationProof,
    VerificationWarning,
    WorkflowDigest,
};

}
