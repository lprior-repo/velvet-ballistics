use super::*;
use crate::compat::SchemaVersion;
use crate::{RecordKind, constants::CURRENT_SCHEMA_VERSION, types::RecordEnvelope};
use vb_core::{SlotIdx, StepIdx};

fn inputs(
    boundary: CompatBoundary,
    held: SchemaVersion,
    required: SchemaVersion,
    migration_available: bool,
    replay_only: bool,
) -> CompatInputs {
    CompatInputs {
        boundary,
        held,
        required,
        migration_available,
        replay_only,
    }
}

fn v(major: u16, minor: u16, patch: u16) -> SchemaVersion {
    SchemaVersion::new(major, minor, patch)
}

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

fn journaled_decisions(
    journal: &FjallJournal,
    run: RunId,
) -> Result<Vec<CompatDecision>, JournalError> {
    Ok(journal
        .events_for_run(run)?
        .into_iter()
        .filter_map(|event| match event {
            JournalEvent::CompatibilityDecisionEvent { decision, .. } => Some(decision),
            _ => None,
        })
        .collect())
}

#[test]
fn artifact_ir_version_inputs_classify_against_current() {
    use crate::compat::CURRENT_IR_VERSION;
    assert_eq!(CURRENT_IR_VERSION, v(2, 0, 0));
    let current = super::artifact_ir_version_inputs(v(2, 0, 0));
    assert_eq!(current.boundary, CompatBoundary::IrVersion);
    assert_eq!(current.required, CURRENT_IR_VERSION);
    assert!(!current.migration_available);
    assert!(!current.replay_only);
    assert_eq!(classify(current).class, CompatibilityClass::Identical);
    assert!(
        classify(current).class.authorizes_live_effect(),
        "identical IR version authorizes live effects"
    );
    let newer_minor = super::artifact_ir_version_inputs(v(2, 2, 0));
    assert_eq!(
        classify(newer_minor).class,
        CompatibilityClass::ForwardCompatible
    );
    assert!(
        classify(newer_minor).class.authorizes_live_effect(),
        "same-major newer artifact is forward compatible"
    );
    let legacy_major = super::artifact_ir_version_inputs(v(1, 0, 0));
    assert_eq!(classify(legacy_major).class, CompatibilityClass::Rejected);
    assert!(
        !classify(legacy_major).class.authorizes_live_effect(),
        "legacy postcard layout cannot authorize live effects"
    );
    let future_major = super::artifact_ir_version_inputs(v(3, 0, 0));
    assert_eq!(classify(future_major).class, CompatibilityClass::Rejected);
    assert!(
        !classify(future_major).class.authorizes_live_effect(),
        "undeclared major-line change fails closed"
    );
}

#[test]
fn rule_digest_is_deterministic_and_rule_specific() {
    let first = compat_rule_digest(CompatBoundary::IrVersion, CompatRule::IdenticalVersions);
    let again = compat_rule_digest(CompatBoundary::IrVersion, CompatRule::IdenticalVersions);
    assert_eq!(first, again);
    assert_ne!(
        first,
        compat_rule_digest(
            CompatBoundary::IrVersion,
            CompatRule::SameMajorNewerConsumer
        )
    );
    assert_ne!(
        first,
        compat_rule_digest(CompatBoundary::ActionAbi, CompatRule::IdenticalVersions)
    );
    assert_ne!(first, [0u8; 32]);
}

#[test]
fn schema_version_digest_is_deterministic_and_version_specific() {
    let first = schema_version_digest(v(1, 0, 0));
    let again = schema_version_digest(v(1, 0, 0));
    assert_eq!(first, again);
    assert_ne!(first, schema_version_digest(v(1, 0, 1)));
    assert_ne!(first, schema_version_digest(v(1, 1, 0)));
    assert_ne!(first, schema_version_digest(v(2, 0, 0)));
    assert_ne!(first, [0u8; 32]);
}

#[test]
fn boundary_matrix_covers_all_twelve_boundaries() {
    let cases: [(
        CompatBoundary,
        SchemaVersion,
        SchemaVersion,
        bool,
        bool,
        CompatibilityClass,
    ); 12] = [
        (
            CompatBoundary::IrVersion,
            v(1, 0, 0),
            v(1, 0, 0),
            false,
            false,
            CompatibilityClass::Identical,
        ),
        (
            CompatBoundary::ActionAbi,
            v(1, 0, 0),
            v(1, 1, 0),
            false,
            false,
            CompatibilityClass::BackwardCompatible,
        ),
        (
            CompatBoundary::InputOutputSchema,
            v(1, 1, 0),
            v(1, 0, 0),
            false,
            false,
            CompatibilityClass::ForwardCompatible,
        ),
        (
            CompatBoundary::PolicyInputSchema,
            v(1, 0, 0),
            v(2, 0, 0),
            true,
            false,
            CompatibilityClass::MigrationRequired,
        ),
        (
            CompatBoundary::SignalSchema,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            true,
            CompatibilityClass::ReplayOnly,
        ),
        (
            CompatBoundary::JournalEventVersion,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            false,
            CompatibilityClass::Rejected,
        ),
        (
            CompatBoundary::SnapshotVersion,
            v(3, 2, 1),
            v(3, 2, 1),
            false,
            false,
            CompatibilityClass::Identical,
        ),
        (
            CompatBoundary::DebugMapVersion,
            v(2, 0, 0),
            v(2, 3, 0),
            false,
            false,
            CompatibilityClass::BackwardCompatible,
        ),
        (
            CompatBoundary::ResourceContract,
            v(2, 3, 0),
            v(2, 0, 0),
            false,
            false,
            CompatibilityClass::ForwardCompatible,
        ),
        (
            CompatBoundary::IncidentBundle,
            v(1, 0, 0),
            v(2, 0, 0),
            true,
            false,
            CompatibilityClass::MigrationRequired,
        ),
        (
            CompatBoundary::SdkAbi,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            true,
            CompatibilityClass::ReplayOnly,
        ),
        (
            CompatBoundary::ArtifactEnvelope,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            false,
            CompatibilityClass::Rejected,
        ),
    ];
    assert_eq!(CompatBoundary::ALL.len(), 12);
    for (boundary, held, required, migration, replay, class) in cases {
        let decision = decide_boundary(
            inputs(boundary, held, required, migration, replay),
            [1u8; 32],
            [2u8; 32],
        );
        assert_eq!(decision.class, class, "boundary {boundary:?}");
        assert_eq!(decision.boundary, boundary);
        assert_eq!(decision.old_schema_digest, [1u8; 32]);
        assert_eq!(decision.new_schema_digest, [2u8; 32]);
        assert_eq!(
            decision.rule_digest,
            compat_rule_digest(boundary, decision.rule),
            "boundary {boundary:?}"
        );
    }
}

#[test]
fn journal_round_trip_for_decision_event() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7);
    let decision = decide_boundary(
        inputs(
            CompatBoundary::ArtifactEnvelope,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            true,
        ),
        [1u8; 32],
        [2u8; 32],
    );
    journal_compat_decision(&journal, run, EventSeq::new(0), decision)?;
    let found = journaled_decisions(&journal, run)?;
    check_assert_eq!(found.len(), 1);
    check_assert_eq!(found[0], decision);
    check_assert_eq!(found[0].class, CompatibilityClass::ReplayOnly);
    Ok(())
}

#[test]
fn admission_gate_blocks_migration_required_but_journals_first()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(11);
    let result = gate_admission(
        &journal,
        run,
        EventSeq::new(0),
        inputs(
            CompatBoundary::IrVersion,
            v(1, 0, 0),
            v(2, 0, 0),
            true,
            false,
        ),
        [1u8; 32],
        [2u8; 32],
    );
    check_condition!(matches!(
        result,
        Err(CompatGateError::Compat(CompatError::MigrationRequired {
            boundary: CompatBoundary::IrVersion,
        }))
    ));
    let found = journaled_decisions(&journal, run)?;
    check_assert_eq!(found.len(), 1);
    check_assert_eq!(found[0].class, CompatibilityClass::MigrationRequired);
    Ok(())
}

#[test]
fn admission_gate_blocks_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(12);
    let result = gate_admission(
        &journal,
        run,
        EventSeq::new(0),
        inputs(
            CompatBoundary::JournalEventVersion,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            false,
        ),
        [1u8; 32],
        [2u8; 32],
    );
    check_condition!(matches!(
        result,
        Err(CompatGateError::Compat(CompatError::Rejected { .. }))
    ));
    check_assert_eq!(journaled_decisions(&journal, run)?.len(), 1);
    Ok(())
}

#[test]
fn replay_only_passes_admission_but_never_live_dispatch() -> Result<(), Box<dyn std::error::Error>>
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(13);
    let decision = gate_admission(
        &journal,
        run,
        EventSeq::new(0),
        inputs(CompatBoundary::SdkAbi, v(1, 0, 0), v(2, 0, 0), false, true),
        [1u8; 32],
        [2u8; 32],
    )?;
    check_assert_eq!(decision.class, CompatibilityClass::ReplayOnly);
    check_assert_eq!(
        gate_live_dispatch(decision),
        Err(CompatError::ReplayOnlyLiveEffect {
            boundary: CompatBoundary::SdkAbi,
        })
    );
    check_condition!(decision.authorize_replay().is_ok());
    Ok(())
}

#[test]
fn compatible_versions_pass_both_gates() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(14);
    let decision = gate_admission(
        &journal,
        run,
        EventSeq::new(0),
        inputs(
            CompatBoundary::ActionAbi,
            v(1, 0, 0),
            v(1, 1, 0),
            false,
            false,
        ),
        [1u8; 32],
        [2u8; 32],
    )?;
    check_assert_eq!(decision.class, CompatibilityClass::BackwardCompatible);
    check_condition!(gate_live_dispatch(decision).is_ok());
    Ok(())
}

#[test]
fn journal_envelope_classification() {
    use crate::events::classify_journal_envelope;
    let event = JournalEvent::StepSucceeded {
        run: RunId::new(21),
        seq: EventSeq::new(1),
        step: StepIdx::new(0),
        output: SlotIdx::new(0),
    };
    let matching = RecordEnvelope {
        magic: 0,
        schema_version: CURRENT_SCHEMA_VERSION,
        record_kind: RecordKind::StepSucceeded.id(),
        sequence: 1,
    };
    assert_eq!(
        classify_journal_envelope(&matching, &event),
        CompatibilityClass::Identical
    );
    let legacy = RecordEnvelope {
        magic: 0,
        schema_version: CURRENT_SCHEMA_VERSION,
        record_kind: RecordKind::SlotWritten.id(),
        sequence: 1,
    };
    assert_eq!(
        classify_journal_envelope(&legacy, &event),
        CompatibilityClass::BackwardCompatible
    );
    let unknown_schema = RecordEnvelope {
        magic: 0,
        schema_version: 99,
        record_kind: RecordKind::StepSucceeded.id(),
        sequence: 1,
    };
    assert_eq!(
        classify_journal_envelope(&unknown_schema, &event),
        CompatibilityClass::Rejected
    );
    let mismatched = RecordEnvelope {
        magic: 0,
        schema_version: CURRENT_SCHEMA_VERSION,
        record_kind: RecordKind::ActionFailed.id(),
        sequence: 1,
    };
    assert_eq!(
        classify_journal_envelope(&mismatched, &event),
        CompatibilityClass::Rejected
    );
}

#[test]
fn wire_seam_preserves_journal_barrier_errors() {
    use crate::codec::validation::validate_schema_version;
    assert!(validate_schema_version(CURRENT_SCHEMA_VERSION).is_ok());
    assert!(matches!(
        validate_schema_version(0),
        Err(JournalError::MigrationRequired {
            from: 0,
            to: CURRENT_SCHEMA_VERSION
        })
    ));
    for unknown in [2, 3, 99, u16::MAX] {
        assert!(
            matches!(
                validate_schema_version(unknown),
                Err(JournalError::UnsupportedSchemaVersion { version })
                if version == unknown
            ),
            "unknown wire version {unknown} must fail closed"
        );
    }
}

#[test]
fn evidence_routing_maps_legacy_to_migration_and_unknown_to_reject() {
    use crate::admission::verification::{EVIDENCE_VERSION, classify_evidence_held};
    assert!(matches!(
        classify_evidence_held(1),
        JournalError::MigrationRequired {
            from: 1,
            to: EVIDENCE_VERSION
        }
    ));
    assert!(matches!(
        classify_evidence_held(2),
        JournalError::MigrationRequired {
            from: 2,
            to: EVIDENCE_VERSION
        }
    ));
    for unknown in [0, 4, 99, u16::MAX] {
        assert!(
            matches!(
                classify_evidence_held(unknown),
                JournalError::UnsupportedSchemaVersion { version }
                if version == unknown
            ),
            "unknown evidence version {unknown} must fail closed"
        );
    }
}

#[test]
fn sdk_absent_and_future_metadata_fail_closed() {
    use crate::compat::{CompatInputs, classify};
    let absent = CompatDecision::decide(
        super::sdk_absent_inputs(),
        CompatDigests {
            rule_digest: super::compat_rule_digest(
                CompatBoundary::SdkAbi,
                CompatRule::MajorChangeUnsupported,
            ),
            old_schema_digest: [0u8; 32],
            new_schema_digest: [0u8; 32],
        },
    );
    assert_eq!(absent.class, CompatibilityClass::Rejected);
    assert_eq!(absent.boundary, CompatBoundary::SdkAbi);
    assert!(absent.blocks_dispatch());
    assert!(absent.authorize_live_effect().is_err());
    assert!(absent.authorize_replay().is_err());
    for future in [2, 99, u16::MAX] {
        let inputs = CompatInputs {
            boundary: CompatBoundary::SdkAbi,
            held: SchemaVersion::from_major(future),
            required: SchemaVersion::from_major(CURRENT_SCHEMA_VERSION),
            migration_available: false,
            replay_only: false,
        };
        assert_eq!(
            classify(inputs).class,
            CompatibilityClass::Rejected,
            "future SDK major {future} must fail closed"
        );
    }
}

#[test]
fn gate_run_start_blocks_journaled_replay_only_and_migration()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(31);
    check_condition!(super::gate_run_start(&journal, run)?.is_empty());
    let replay_only = super::gate_admission(
        &journal,
        run,
        EventSeq::new(0),
        inputs(
            CompatBoundary::ArtifactEnvelope,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            true,
        ),
        [1u8; 32],
        [2u8; 32],
    )?;
    check_assert_eq!(replay_only.class, CompatibilityClass::ReplayOnly);
    check_condition!(
        matches!(
            super::gate_run_start(&journal, run),
            Err(CompatGateError::Compat(
                CompatError::ReplayOnlyLiveEffect { boundary }
            )) if boundary == CompatBoundary::ArtifactEnvelope
        ),
        "journaled replay-only decision must block run start"
    );
    check_condition!(replay_only.authorize_replay().is_ok());
    let migration_run = RunId::new(32);
    check_condition!(
        super::gate_admission(
            &journal,
            migration_run,
            EventSeq::new(0),
            inputs(
                CompatBoundary::IrVersion,
                v(1, 0, 0),
                v(2, 0, 0),
                true,
                false,
            ),
            [1u8; 32],
            [2u8; 32],
        )
        .is_err()
    );
    check_condition!(
        matches!(
            super::gate_run_start(&journal, migration_run),
            Err(CompatGateError::Compat(CompatError::MigrationRequired {
                boundary
            })) if boundary == CompatBoundary::IrVersion
        ),
        "journaled migration-required decision must block run start"
    );
    Ok(())
}

#[test]
fn reopen_preserves_decision_rule_and_schema_digests() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let run = RunId::new(41);
    let wanted: [(CompatBoundary, SchemaVersion, SchemaVersion, bool, bool); 4] = [
        (
            CompatBoundary::IrVersion,
            v(1, 0, 0),
            v(1, 0, 0),
            false,
            false,
        ),
        (
            CompatBoundary::ActionAbi,
            v(1, 0, 0),
            v(2, 0, 0),
            true,
            false,
        ),
        (CompatBoundary::SdkAbi, v(1, 0, 0), v(2, 0, 0), false, true),
        (
            CompatBoundary::ArtifactEnvelope,
            v(1, 0, 0),
            v(2, 0, 0),
            false,
            false,
        ),
    ];
    let mut seq_no = 0u64;
    {
        let journal = FjallJournal::open(temp.path(), None)?;
        for (boundary, held, required, migration, replay) in wanted {
            let seq = EventSeq::new(seq_no);
            seq_no = seq_no.saturating_add(1);
            let outcome = super::gate_admission(
                &journal,
                run,
                seq,
                inputs(boundary, held, required, migration, replay),
                [0xABu8; 32],
                [0xCDu8; 32],
            );
            let admission = match outcome {
                Ok(decision) => Ok((decision.boundary, decision.class)),
                Err(CompatGateError::Compat(error)) => Err(error),
                Err(CompatGateError::Journal(error)) => return Err(error.into()),
            };
            let expected = match boundary {
                CompatBoundary::IrVersion => Ok((boundary, CompatibilityClass::Identical)),
                CompatBoundary::ActionAbi => Err(CompatError::MigrationRequired { boundary }),
                CompatBoundary::SdkAbi => Ok((boundary, CompatibilityClass::ReplayOnly)),
                CompatBoundary::ArtifactEnvelope => Err(CompatError::Rejected { boundary }),
                _ => return Err(format!("missing admission expectation for {boundary:?}").into()),
            };
            check_assert_eq!(admission, expected);
        }
    }
    let reopened = FjallJournal::open(temp.path(), None)?;
    let found = super::compat_decisions_for_run(&reopened, run)?;
    check_assert_eq!(found.len(), wanted.len());
    for (decision, (boundary, held, required, migration, replay)) in found.iter().zip(wanted) {
        let expected = super::decide_boundary(
            inputs(boundary, held, required, migration, replay),
            [0xABu8; 32],
            [0xCDu8; 32],
        );
        check_assert_eq!(*decision, expected);
        check_assert_eq!(decision.boundary, boundary);
        check_assert_eq!(decision.old_schema_digest, [0xABu8; 32]);
        check_assert_eq!(decision.new_schema_digest, [0xCDu8; 32]);
        check_assert_eq!(
            decision.rule_digest,
            super::compat_rule_digest(boundary, decision.rule)
        );
    }
    Ok(())
}
