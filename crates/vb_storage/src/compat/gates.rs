const RULE_DIGEST_DOMAIN: &[u8] = b"velvet-ballistics/compat-rule/v1";

#[must_use]
pub fn compat_rule_digest(boundary: CompatBoundary, rule: CompatRule) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(
        RULE_DIGEST_DOMAIN
            .len()
            .saturating_add(boundary.name().len())
            .saturating_add(rule.name().len())
            .saturating_add(2),
    );
    bytes.extend_from_slice(RULE_DIGEST_DOMAIN);
    bytes.push(b'/');
    bytes.extend_from_slice(boundary.name().as_bytes());
    bytes.push(b'/');
    bytes.extend_from_slice(rule.name().as_bytes());
    *blake3::hash(&bytes).as_bytes()
}

const SCHEMA_VERSION_DIGEST_DOMAIN: &[u8] = b"velvet-ballistics/compat-schema-version/v1";

#[must_use]
pub fn schema_version_digest(version: SchemaVersion) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(SCHEMA_VERSION_DIGEST_DOMAIN.len().saturating_add(6));
    bytes.extend_from_slice(SCHEMA_VERSION_DIGEST_DOMAIN);
    bytes.extend_from_slice(&version.major.to_le_bytes());
    bytes.extend_from_slice(&version.minor.to_le_bytes());
    bytes.extend_from_slice(&version.patch.to_le_bytes());
    *blake3::hash(&bytes).as_bytes()
}

#[must_use]
pub fn decide_boundary(
    inputs: CompatInputs,
    old_schema_digest: [u8; 32],
    new_schema_digest: [u8; 32],
) -> CompatDecision {
    let classification = classify(inputs);
    CompatDecision::decide(
        inputs,
        CompatDigests {
            rule_digest: compat_rule_digest(inputs.boundary, classification.rule),
            old_schema_digest,
            new_schema_digest,
        },
    )
}

pub fn journal_compat_decision(
    journal: &FjallJournal,
    run: RunId,
    seq: EventSeq,
    decision: CompatDecision,
) -> Result<(), JournalError> {
    journal.append_strict(&JournalEvent::CompatibilityDecisionEvent { run, seq, decision })
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CompatGateError {
    #[error("compatibility gate blocked: {0}")]
    Compat(#[from] CompatError),
    #[error("compatibility decision journaling failed: {0}")]
    Journal(#[from] JournalError),
}

pub fn gate_admission(
    journal: &FjallJournal,
    run: RunId,
    seq: EventSeq,
    inputs: CompatInputs,
    old_schema_digest: [u8; 32],
    new_schema_digest: [u8; 32],
) -> Result<CompatDecision, CompatGateError> {
    let decision = decide_boundary(inputs, old_schema_digest, new_schema_digest);
    journal_compat_decision(journal, run, seq, decision)?;
    match decision.class {
        CompatibilityClass::MigrationRequired => {
            Err(CompatGateError::Compat(CompatError::MigrationRequired {
                boundary: decision.boundary,
            }))
        }
        CompatibilityClass::Rejected => Err(CompatGateError::Compat(CompatError::Rejected {
            boundary: decision.boundary,
        })),
        CompatibilityClass::Identical
        | CompatibilityClass::BackwardCompatible
        | CompatibilityClass::ForwardCompatible
        | CompatibilityClass::ReplayOnly => Ok(decision),
    }
}

pub fn gate_live_dispatch(decision: CompatDecision) -> Result<(), CompatError> {
    decision.authorize_live_effect()
}

#[must_use]
pub const fn wire_version_inputs(
    boundary: CompatBoundary,
    held: u16,
    required: u16,
    migration_available: bool,
    replay_only: bool,
) -> CompatInputs {
    CompatInputs {
        boundary,
        held: SchemaVersion::from_major(held),
        required: SchemaVersion::from_major(required),
        migration_available,
        replay_only,
    }
}

#[must_use]
pub const fn artifact_ir_version_inputs(held: SchemaVersion) -> CompatInputs {
    CompatInputs {
        boundary: CompatBoundary::IrVersion,
        held,
        required: crate::compat::CURRENT_IR_VERSION,
        migration_available: false,
        replay_only: false,
    }
}

#[must_use]
pub const fn sdk_absent_inputs() -> CompatInputs {
    CompatInputs {
        boundary: CompatBoundary::SdkAbi,
        held: SchemaVersion::from_major(0),
        required: SchemaVersion::from_major(CURRENT_SCHEMA_VERSION),
        migration_available: false,
        replay_only: false,
    }
}

pub fn compat_decisions_for_run(
    journal: &FjallJournal,
    run: RunId,
) -> Result<Vec<CompatDecision>, JournalError> {
    let mut decisions = Vec::new();
    for event in journal.events_for_run_full(run)? {
        if let JournalEvent::CompatibilityDecisionEvent { decision, .. } = event {
            decisions.push(decision);
        }
    }
    Ok(decisions)
}

pub fn gate_run_start(
    journal: &FjallJournal,
    run: RunId,
) -> Result<Vec<CompatDecision>, CompatGateError> {
    let decisions = compat_decisions_for_run(journal, run)?;
    for decision in decisions.iter().copied() {
        gate_live_dispatch(decision)?;
    }
    Ok(decisions)
}

#[test]
fn version_digest_lanes() -> Result<(), Box<dyn std::error::Error>> {
    let mut seen = std::collections::BTreeSet::new();
    for byte in 1..=u8::MAX {
        for lane in 0..6 {
            let mut raw = [0u8; 6];
            *raw.get_mut(lane).ok_or("version lane")? = byte;
            let [a, b, c, d, e, f] = raw;
            let word = |lo, hi| u16::from(lo) + 256 * u16::from(hi);
            let version = SchemaVersion {
                major: word(a, b),
                minor: word(c, d),
                patch: word(e, f),
            };
            let mut reference = blake3::Hasher::new();
            reference
                .update(b"velvet-ballistics/compat-schema-version/v1")
                .update(&raw);
            let digest = schema_version_digest(version);
            if digest != *reference.finalize().as_bytes() || !seen.insert(digest) {
                return Err("version lane or domain".into());
            }
        }
    }
    Ok(())
}
