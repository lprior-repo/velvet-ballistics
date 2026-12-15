#[test]
fn admission_new_stores_all_fields() {
    let digest = test_digest();
    let run_id = RunId::new(42);
    let caps = CapabilitySet::from_grants(Box::new([Capability::new("".into(), ActionId::new(0))]));
    let admission = RunAdmission::new(digest, run_id, caps.clone(), RuntimePolicy::Strict);
    assert_eq!(admission.artifact_digest(), digest);
    assert_eq!(admission.run_id(), run_id);
    assert_eq!(admission.granted_capabilities(), &caps);
    assert_eq!(admission.policy(), RuntimePolicy::Strict);
}

#[test]
fn admission_artifact_not_found_error_equality() {
    let digest = test_digest();
    let err = AdmissionError::ArtifactNotFound { digest };
    assert_eq!(
        err,
        AdmissionError::ArtifactNotFound {
            digest: test_digest()
        }
    );
}

#[test]
fn admission_capability_denied_error_fields() -> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(5);
    let required = Capability::new("secrets".into(), ActionId::new(5));
    let granted = CapabilitySet::empty();
    let err = AdmissionError::CapabilityDenied {
        action,
        required: required.clone(),
        granted: granted.clone(),
    };
    match err {
        AdmissionError::CapabilityDenied {
            action: a,
            required: r,
            granted: g,
        } => {
            proptest::prop_assert_eq!(a, action);
            proptest::prop_assert_eq!(r, required);
            proptest::prop_assert_eq!(g, granted);
        }
        other => {
            proptest::prop_assert!(false, "expected CapabilityDenied, got {other:?}");
        }
    }
    Ok(())
}

#[test]
fn admission_check_capability_granted() {
    let action = ActionId::new(1);
    let required = Capability::new("network".into(), ActionId::new(1));
    let granted = CapabilitySet::from_grants(Box::new([Capability::new(
        "network".into(),
        ActionId::new(1),
    )]));
    assert_eq!(check_capability(action, &required, &granted), Ok(()));
}

#[test]
fn admission_check_capability_denied() {
    let action = ActionId::new(1);
    let required = Capability::new("network".into(), ActionId::new(1));
    let granted = CapabilitySet::empty();
    let result = check_capability(action, &required, &granted);
    assert_eq!(
        result,
        Err(AdmissionError::CapabilityDenied {
            action,
            required,
            granted,
        })
    );
}

#[test]
fn admission_check_capability_rejects_hierarchical_grant() {
    let action = ActionId::new(99);
    let required = Capability::new("network.rpc".into(), action);
    let granted = CapabilitySet::from_grants(Box::new([Capability::new("network".into(), action)]));
    assert_eq!(
        check_capability(action, &required, &granted),
        Err(AdmissionError::CapabilityDenied {
            action,
            required,
            granted,
        })
    );
}

#[test]
fn admission_check_capability_rejects_partial_prefix_grant() {
    let action = ActionId::new(99);
    let required = Capability::new("network.rpc".into(), action);
    let granted = CapabilitySet::from_grants(Box::new([Capability::new("net".into(), action)]));

    let result = check_capability(action, &required, &granted);

    assert_eq!(
        result,
        Err(AdmissionError::CapabilityDenied {
            action,
            required,
            granted,
        })
    );
}

#[test]
fn admit_artifact_run_rejects_capability_superset() -> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let extra = Capability::new("storage".into(), ActionId::new(8));
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([required]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted =
        CapabilitySet::from_grants(Box::new([Capability::new("network".into(), action), extra]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted,
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 1,
            granted_count: 2,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_capability_duplicate() -> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([required.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([required.clone(), required.clone()]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted,
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 1,
            granted_count: 2,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_count_mismatch_returns_typed_error_not_capability_denied()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let extra = Capability::new("storage".into(), ActionId::new(8));
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([required.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([required.clone(), extra]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted,
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 1,
            granted_count: 2,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_count_mismatch_under_grant_returns_typed_error_not_per_cap_denial()
-> proptest::test_runner::TestCaseResult {
    let network = Capability::new("network.github".into(), ActionId::new(7));
    let filesystem = Capability::new("filesystem.read".into(), ActionId::new(8));
    let extra = Capability::new("storage.write".into(), ActionId::new(9));
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([network.clone(), filesystem.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([network, filesystem, extra]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted,
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 2,
            granted_count: 3,
        })
    );
    Ok(())
}

#[test]
fn capability_count_mismatch_vb_ia7sq_typed_error_not_fabricated_capability_denied()
-> proptest::test_runner::TestCaseResult {
    let network = Capability::new("network.github".into(), ActionId::new(7));
    let filesystem = Capability::new("filesystem.read".into(), ActionId::new(8));
    let kv = Capability::new("kv.write".into(), ActionId::new(9));
    let extra = Capability::new("storage.write".into(), ActionId::new(10));
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([
            network.clone(),
            filesystem.clone(),
            kv.clone(),
        ]))
        .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([network, filesystem, kv, extra]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted,
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 3,
            granted_count: 4,
        })
    );

    let store2 = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([
            Capability::new("a".into(), ActionId::new(1)),
            Capability::new("b".into(), ActionId::new(2)),
            Capability::new("c".into(), ActionId::new(3)),
        ]))
        .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted2 = CapabilitySet::from_grants(Box::new([
        Capability::new("a".into(), ActionId::new(1)),
        Capability::new("b".into(), ActionId::new(2)),
        Capability::new("c".into(), ActionId::new(3)),
        Capability::new("d".into(), ActionId::new(4)),
    ]));
    let result2 = admit_artifact_run(
        &store2,
        RuntimePolicy::Strict,
        RunId::new(2),
        store2.artifact.digest,
        granted2,
    );
    proptest::prop_assert_eq!(
        &result2,
        &Err(AdmissionError::CapabilityCountMismatch {
            required_count: 3,
            granted_count: 4,
        })
    );

    let mapped: RuntimeError = match &result2 {
        Err(AdmissionError::CapabilityCountMismatch {
            required_count,
            granted_count,
        }) => RuntimeError::AdmissionCapabilityCountMismatch {
            required_count: *required_count,
            granted_count: *granted_count,
        },
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected count mismatch, got {other:?}"
            )));
        }
    };
    proptest::prop_assert_eq!(
        mapped,
        RuntimeError::AdmissionCapabilityCountMismatch {
            required_count: 3,
            granted_count: 4,
        }
    );
    Ok(())
}

#[test]
fn admit_artifact_run_count_match_with_missing_capability_still_returns_capability_denied()
-> proptest::test_runner::TestCaseResult {
    let network = Capability::new("network.github".into(), ActionId::new(7));
    let filesystem = Capability::new("filesystem.read".into(), ActionId::new(8));
    let wrong = Capability::new("network.other".into(), ActionId::new(11));
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([network.clone(), filesystem.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([network, wrong]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted.clone(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityDenied {
            action: filesystem.action_id(),
            required: filesystem,
            granted,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_accepts_capability_exact_match() -> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([required.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([required.clone()]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted.clone(),
    );

    let admitted = result.map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!(
            "exact-match capability set must admit: {e:?}"
        ))
    })?;
    proptest::prop_assert_eq!(admitted.granted_capabilities(), &granted);
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_missing_grants_without_allocation()
-> proptest::test_runner::TestCaseResult {
    let network = Capability::new("network.github".into(), ActionId::new(7));
    let filesystem = Capability::new("filesystem.read".into(), ActionId::new(8));
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([network.clone(), filesystem.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([network.clone()]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted.clone(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityDenied {
            action: filesystem.action_id(),
            required: filesystem,
            granted,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_non_exact_grant_without_allocation()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network.github".into(), action);
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([required.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([Capability::new("network".into(), action)]));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted.clone(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityDenied {
            action,
            required,
            granted,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_preserves_non_empty_required_capabilities()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([required.clone()]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let granted = CapabilitySet::from_grants(Box::new([required]));

    let admission = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        granted.clone(),
    );

    proptest::prop_assert!(matches!(admission, Ok(run) if run.granted_capabilities() == &granted));
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_missing_idempotency_gate() -> proptest::test_runner::TestCaseResult {
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.verification.idempotency_verified_claimed = false;
    let store = FixedAcceptedStore { artifact };

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        CapabilitySet::empty(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_keyed_action_without_attestation()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(9);
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.verification.idempotency_keyed = Box::new([action]);
    artifact.verification.idempotency_attested = Box::new([]);
    let store = FixedAcceptedStore { artifact };

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        CapabilitySet::empty(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_does_not_invent_executor_attestation() -> proptest::test_runner::TestCaseResult
{
    let artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let store = FixedAcceptedStore { artifact };

    let admission = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        store.artifact.digest,
        CapabilitySet::empty(),
    );

    let run = admission?;
    let expected: &[ActionId] = &[];
    proptest::prop_assert_eq!(run.idempotency_attested(), expected);
    Ok(())
}

#[test]
fn admission_policy_relaxed_stored() {
    let digest = test_digest();
    let run_id = RunId::new(1);
    let caps = CapabilitySet::empty();
    let admission = RunAdmission::new(digest, run_id, caps, RuntimePolicy::Relaxed);
    assert_eq!(admission.policy(), RuntimePolicy::Relaxed);
}

#[test]
fn admission_policy_journaled_stored() {
    let digest = test_digest();
    let run_id = RunId::new(1);
    let caps = CapabilitySet::empty();
    let admission = RunAdmission::new(digest, run_id, caps, RuntimePolicy::Journaled);
    assert_eq!(admission.policy(), RuntimePolicy::Journaled);
}

#[test]
fn admission_clone_is_equal() {
    let digest = test_digest();
    let run_id = RunId::new(7);
    let caps = CapabilitySet::from_grants(Box::new([Capability::new("".into(), ActionId::new(0))]));
    let original = RunAdmission::new(digest, run_id, caps, RuntimePolicy::Strict);
    let cloned = original.clone();
    assert_eq!(cloned, original);
}

#[test]
fn admission_admit_run_strict_with_present_artifact() -> proptest::test_runner::TestCaseResult {
    let store = FixedAcceptedStore {
        artifact: accepted_artifact_with_caps(Box::new([]))
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    };
    let digest = store.artifact.digest;
    let run_id = RunId::new(1);
    let caps = CapabilitySet::empty();
    let result = admit_run(&store, RuntimePolicy::Strict, digest, run_id, caps.clone());
    let expected_decision = vb_storage::compat::decide_boundary(
        vb_storage::compat::artifact_ir_version_inputs(vb_storage::compat::CURRENT_IR_VERSION),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
    );
    let admission = RunAdmission::new(digest, run_id, caps, RuntimePolicy::Strict)
        .with_ir_compat_decision(expected_decision);
    proptest::prop_assert_eq!(result, Ok(admission.clone()));
    proptest::prop_assert_eq!(admission.artifact_digest(), digest);
    proptest::prop_assert_eq!(admission.run_id(), run_id);
    proptest::prop_assert_eq!(admission.policy(), RuntimePolicy::Strict);
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_future_major_ir_version() -> proptest::test_runner::TestCaseResult {
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.artifact_version = vb_storage::compat::SchemaVersion::new(3, 0, 0);
    let digest = vb_storage::admission::accepted_artifact_digest(&artifact)?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    let store = FixedAcceptedStore { artifact };
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        digest,
        CapabilitySet::empty(),
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(AdmissionError::ArtifactVersionIncompatible { code: 300, .. })
        ),
        "major-line IR change with no declared path must reject with code 300, got {result:?}"
    );
    Ok(())
}

#[test]
fn admit_artifact_run_accepts_same_major_newer_minor_ir_version()
-> proptest::test_runner::TestCaseResult {
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.artifact_version = vb_storage::compat::SchemaVersion::new(2, 2, 0);
    let digest = vb_storage::admission::accepted_artifact_digest(&artifact)?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    let store = FixedAcceptedStore { artifact };
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        digest,
        CapabilitySet::empty(),
    );
    proptest::prop_assert!(
        result.is_ok(),
        "same-major newer-minor IR version is forward compatible and must admit, got {result:?}"
    );
    Ok(())
}

#[test]
fn check_artifact_ir_version_allows_only_live_effect_classes()
-> proptest::test_runner::TestCaseResult {
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let decision = check_artifact_ir_version(&artifact)?;
    proptest::prop_assert_eq!(
        decision.boundary,
        vb_storage::compat::CompatBoundary::IrVersion
    );
    proptest::prop_assert_eq!(
        decision.class,
        vb_storage::compat::CompatibilityClass::Identical
    );
    proptest::prop_assert_eq!(decision.decision_code.code(), 100);
    proptest::prop_assert_eq!(
        decision.old_schema_digest,
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION)
    );
    proptest::prop_assert_eq!(
        decision.new_schema_digest,
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION)
    );
    artifact.artifact_version = vb_storage::compat::SchemaVersion::new(3, 0, 0);
    proptest::prop_assert!(
        matches!(
            check_artifact_ir_version(&artifact),
            Err(AdmissionError::ArtifactVersionIncompatible { code: 300, .. })
        ),
        "future major IR version must not authorize live effects"
    );
    Ok(())
}

#[test]
fn admit_artifact_run_carries_ir_compat_decision() -> proptest::test_runner::TestCaseResult {
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let digest = vb_storage::admission::accepted_artifact_digest(&artifact)?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    let store = FixedAcceptedStore { artifact };
    let admission = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        digest,
        CapabilitySet::empty(),
    )?;
    let decision = admission.ir_compat_decision().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "strict admission must carry the IR compat decision",
        )
    })?;
    proptest::prop_assert_eq!(
        decision.class,
        vb_storage::compat::CompatibilityClass::Identical
    );
    proptest::prop_assert_eq!(decision.decision_code.code(), 100);
    Ok(())
}

#[test]
fn admit_artifact_run_carries_forward_compat_decision() -> proptest::test_runner::TestCaseResult {
    let mut artifact = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.artifact_version = vb_storage::compat::SchemaVersion::new(2, 2, 0);
    let digest = vb_storage::admission::accepted_artifact_digest(&artifact)?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    let store = FixedAcceptedStore { artifact };
    let admission = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        digest,
        CapabilitySet::empty(),
    )?;
    let decision = admission.ir_compat_decision().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "strict admission must carry the IR compat decision",
        )
    })?;
    proptest::prop_assert_eq!(
        decision.class,
        vb_storage::compat::CompatibilityClass::ForwardCompatible
    );
    proptest::prop_assert_eq!(decision.decision_code.code(), 102);
    Ok(())
}

#[test]
fn admit_artifact_run_relaxed_carries_no_ir_compat_decision()
-> proptest::test_runner::TestCaseResult {
    let admission = admit_artifact_run(
        &FixedAcceptedStore {
            artifact: accepted_artifact_with_caps(Box::new([]))
                .map_err(proptest::test_runner::TestCaseError::fail)?,
        },
        RuntimePolicy::Relaxed,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    )?;
    proptest::prop_assert_eq!(admission.ir_compat_decision(), None);
    Ok(())
}

#[test]
fn admission_admit_run_strict_rejects_loaded_digest_mismatch()
-> proptest::test_runner::TestCaseResult {
    struct MismatchedAcceptedStore;
    impl AcceptedArtifactStore for MismatchedAcceptedStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let found = WorkflowDigest::from_bytes([0x42; 32]);
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.digest = found;
            artifact.source_digest = found;
            artifact.verification.digest = found;
            Ok(artifact)
        }
    }
    let requested = test_digest();

    let result = admit_run(
        &MismatchedAcceptedStore,
        RuntimePolicy::Strict,
        requested,
        RunId::new(1),
        CapabilitySet::empty(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admission_admit_run_strict_rejects_loaded_proof_digest_mismatch()
-> proptest::test_runner::TestCaseResult {
    struct MismatchedProofStore;
    impl AcceptedArtifactStore for MismatchedProofStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.digest = WorkflowDigest::from_bytes([0x42; 32]);
            Ok(artifact)
        }
    }
    let requested = accepted_artifact_with_caps(Box::new([]))
        .map_err(proptest::test_runner::TestCaseError::fail)?
        .digest;

    let result = admit_run(
        &MismatchedProofStore,
        RuntimePolicy::Strict,
        requested,
        RunId::new(1),
        CapabilitySet::empty(),
    );

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactDigestMismatch {
            requested,
            found: WorkflowDigest::from_bytes([0x42; 32]),
        })
    );
    Ok(())
}

#[test]
fn admission_admit_run_relaxed_without_artifact() {
    struct NeverPresentStore;
    impl AcceptedArtifactStore for NeverPresentStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::ArtifactNotFound {
                digest: WorkflowDigest::from_bytes([0u8; 32]),
            })
        }
    }
    let store = NeverPresentStore;
    let digest = test_digest();
    let run_id = RunId::new(1);
    let caps = CapabilitySet::empty();
    let result = admit_run(&store, RuntimePolicy::Relaxed, digest, run_id, caps);
    assert_eq!(
        result,
        Ok(RunAdmission::new(
            digest,
            run_id,
            CapabilitySet::empty(),
            RuntimePolicy::Relaxed,
        ))
    );
}

#[test]
fn admission_admit_run_strict_without_artifact_rejected() {
    struct NeverPresentStore;
    impl AcceptedArtifactStore for NeverPresentStore {
        fn load_accepted_artifact(
            &self,
            digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::ArtifactNotFound { digest })
        }
    }
    let store = NeverPresentStore;
    let digest = test_digest();
    let run_id = RunId::new(1);
    let caps = CapabilitySet::empty();
    let result = admit_run(&store, RuntimePolicy::Strict, digest, run_id, caps);
    assert_eq!(result, Err(AdmissionError::ArtifactNotFound { digest }));
}

#[test]
fn admission_admit_run_journaled_without_artifact_rejected() {
    struct NeverPresentStore;
    impl AcceptedArtifactStore for NeverPresentStore {
        fn load_accepted_artifact(
            &self,
            digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::ArtifactNotFound { digest })
        }
    }
    let store = NeverPresentStore;
    let digest = test_digest();
    let run_id = RunId::new(1);
    let caps = CapabilitySet::empty();
    let result = admit_run(&store, RuntimePolicy::Journaled, digest, run_id, caps);
    assert_eq!(result, Err(AdmissionError::ArtifactNotFound { digest }));
}

#[test]
fn load_accepted_artifact_returns_postcard_decode_failed() {
    struct PostcardFailingStore;
    impl AcceptedArtifactStore for PostcardFailingStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::PostcardDecodeFailed)
        }
    }
    let store = PostcardFailingStore;
    let result = store.load_accepted_artifact(test_digest());
    assert_eq!(result, Err(ArtifactEnvelopeError::PostcardDecodeFailed));
}

#[test]
fn load_accepted_artifact_returns_invalid_gate_count() {
    struct WrongGateCountStore;
    impl AcceptedArtifactStore for WrongGateCountStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            Err(ArtifactEnvelopeError::InvalidGateCount {
                found: 7,
                required: 15,
            })
        }
    }
    let store = WrongGateCountStore;
    let result = store.load_accepted_artifact(test_digest());
    assert_eq!(
        result,
        Err(ArtifactEnvelopeError::InvalidGateCount {
            found: 7,
            required: 15
        })
    );
}

#[test]
fn admit_artifact_run_rejects_missing_bounded_flag() -> proptest::test_runner::TestCaseResult {
    struct BoundedFalseStore;
    impl AcceptedArtifactStore for BoundedFalseStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.bounded_claimed = false;
            Ok(artifact)
        }
    }
    let store = BoundedFalseStore;
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_forged_taint_safe_claim() -> proptest::test_runner::TestCaseResult {
    struct TaintSafeFalseStore;
    impl AcceptedArtifactStore for TaintSafeFalseStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.taint_safe_claimed = true;
            Ok(artifact)
        }
    }
    let store = TaintSafeFalseStore;
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_forged_retry_safe_claim() -> proptest::test_runner::TestCaseResult {
    struct RetrySafeFalseStore;
    impl AcceptedArtifactStore for RetrySafeFalseStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.retry_safe_claimed = true;
            Ok(artifact)
        }
    }
    let store = RetrySafeFalseStore;
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_forged_durable_claim() -> proptest::test_runner::TestCaseResult {
    struct DurableFalseStore;
    impl AcceptedArtifactStore for DurableFalseStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.durable = true;
            Ok(artifact)
        }
    }
    let store = DurableFalseStore;
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_forged_replayable_claim() -> proptest::test_runner::TestCaseResult {
    struct ReplayableFalseStore;
    impl AcceptedArtifactStore for ReplayableFalseStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.replayable_claimed = true;
            Ok(artifact)
        }
    }
    let store = ReplayableFalseStore;
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_missing_idempotency_verified_flag()
-> proptest::test_runner::TestCaseResult {
    struct IdempotencyVerifiedFalseStore;
    impl AcceptedArtifactStore for IdempotencyVerifiedFalseStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.idempotency_verified_claimed = false;
            Ok(artifact)
        }
    }
    let store = IdempotencyVerifiedFalseStore;
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_missing_idempotency_attestation()
-> proptest::test_runner::TestCaseResult {
    struct MissingAttestationStore {
        action: ActionId,
    }
    impl AcceptedArtifactStore for MissingAttestationStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.verification.idempotency_keyed = Box::new([self.action]);
            artifact.verification.idempotency_attested = Box::new([]);
            Ok(artifact)
        }
    }
    let store = MissingAttestationStore {
        action: ActionId::new(42),
    };
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        test_digest(),
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_returns_digest_mismatch() -> proptest::test_runner::TestCaseResult {
    struct MismatchedDigestStore;
    impl AcceptedArtifactStore for MismatchedDigestStore {
        fn load_accepted_artifact(
            &self,
            _digest: WorkflowDigest,
        ) -> Result<vb_storage::admission::AcceptedArtifact, ArtifactEnvelopeError> {
            let wrong_digest = WorkflowDigest::from_bytes([0x42; 32]);
            let mut artifact = accepted_artifact_with_caps(Box::new([]))
                .map_err(|_| ArtifactEnvelopeError::ArtifactEvidenceInvalid)?;
            artifact.digest = wrong_digest;
            artifact.source_digest = wrong_digest;
            artifact.verification.digest = wrong_digest;
            Ok(artifact)
        }
    }
    let store = MismatchedDigestStore;
    let requested = test_digest();
    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(1),
        requested,
        CapabilitySet::empty(),
    );
    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_rejects_extra_cap_when_required_capabilities_has_duplicates()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let extra = Capability::new("storage".into(), ActionId::new(8));
    let mut artifact = accepted_artifact_with_caps(Box::new([required.clone()]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.required_capabilities = Box::new([required.clone(), required.clone()]);
    let granted = CapabilitySet::from_grants(Box::new([required, extra]));

    let result = super::verify_admission_capabilities(&artifact, &granted);

    proptest::prop_assert_eq!(
        result,
        Err(AdmissionError::CapabilityCountMismatch {
            required_count: 1,
            granted_count: 2,
        })
    );
    Ok(())
}

#[test]
fn admit_artifact_run_accepts_distinct_cap_when_required_capabilities_has_duplicates()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(7);
    let required = Capability::new("network".into(), action);
    let mut artifact = accepted_artifact_with_caps(Box::new([required.clone()]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    artifact.required_capabilities = Box::new([required.clone(), required.clone()]);
    let granted = CapabilitySet::from_grants(Box::new([required]));

    let result = super::verify_admission_capabilities(&artifact, &granted);

    proptest::prop_assert!(
        result.is_ok(),
        "expected exact distinct capability set to admit, got {result:?}"
    );
    Ok(())
}
