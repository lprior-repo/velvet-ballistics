mod recovery_verifier_contract_tests {
    use super::*;
    use crate::admission::StorageArtifactStore;
    use crate::admission::{verify_stored_artifact, verify_stored_artifact_detailed};
    use crate::journal::StorageRuntimeJournal;
    use crate::runtime::RecoveryArtifactWorkflow;
    use vb_core::Capability;
    use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
    use vb_core::action_pack::{CapabilityScopeSpec, RecoveryClass};
    use vb_storage::admission::{AcceptedArtifact, submit_artifact_with_contracts};

    fn build_honest_journaled_artifact(
        journal: &Arc<vb_storage::FjallJournal>,
    ) -> Result<AcceptedArtifact, Box<dyn std::error::Error>> {
        let workflow = finished_workflow().ok_or("failed to build finished workflow fixture")?;
        let mut parts = workflow.to_parts();
        parts.digest = vb_core::WorkflowDigest::from_bytes([0; 32]);
        let canonical = postcard::to_allocvec(&parts).map_err(|e| format!("serialize: {}", e))?;
        parts.digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
        let honest = vb_core::CompiledWorkflow::try_from_parts(parts)
            .map_err(|e| format!("recompile: {}", e))?;

        Ok(
            submit_artifact_with_contracts(journal, &honest, RuntimePolicy::Journaled, &[])
                .map_err(|e| format!("submit: {}", e))?,
        )
    }

    fn build_honest_strict_artifact(
        journal: &Arc<vb_storage::FjallJournal>,
        catalog: &vb_storage::executor::ExecutorCatalog,
    ) -> Result<AcceptedArtifact, Box<dyn std::error::Error>> {
        let wf = action_then_finish_workflow()
            .ok_or("failed to build action_then_finish workflow fixture")?;
        let mut parts = wf.to_parts();

        let first_node = parts
            .nodes
            .first_mut()
            .ok_or("expected at least one node in workflow")?;
        if let CompiledNodeKind::Do { action, .. } = &mut first_node.kind {
            *action = ActionId::new(0);
        } else {
            return Err("expected Do node at entry".into());
        }

        parts.digest = vb_core::WorkflowDigest::from_bytes([0; 32]);
        let canonical = postcard::to_allocvec(&parts).map_err(|e| format!("serialize: {}", e))?;
        parts.digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
        let honest = vb_core::CompiledWorkflow::try_from_parts(parts)
            .map_err(|e| format!("recompile: {}", e))?;

        let action = ActionId::new(0);
        let cap = Capability::new("velvet.register.write".into(), action);
        let contract = ActionContract {
            id: action,
            name: ActionName::new("recovery-packed")?,
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 1024,
            max_output_bytes: 1024,
            timeout_ms: 5000,
            idempotency: Idempotency::IdempotentExternal,
            side_effect: SideEffect::Writes,
            retry_safety: RetrySafety::KeyRequired,
            required_capabilities: Box::new([cap]),
        };

        let scope = CapabilityScopeSpec {
            namespace: 15,
            key: 29,
        };
        let pack = catalog
            .register_pack(&contract, scope, RecoveryClass::ReconcileReceipt)
            .map_err(|e| format!("register_pack: {}", e))?;

        let contracts = Box::new([contract]);
        Ok(catalog
            .submit_artifact(
                journal,
                &honest,
                RuntimePolicy::Strict,
                contracts.as_slice(),
                &[pack],
            )
            .map_err(|e| format!("submit_artifact: {}", e))?)
    }

    #[test]
    fn strict_runtime_rejects_journaled_artifact_at_detailed_verifier()
    -> proptest::test_runner::TestCaseResult {
        let tmp = tempfile::tempdir()?;
        let journal = Arc::new(vb_storage::FjallJournal::open(
            tmp.path(),
            Some(vb_storage::FjallConfig::default()),
        )?);

        let artifact = build_honest_journaled_artifact(&journal)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

        let pre_stored = journal.compiled_ir(artifact.digest)?.ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "artifact not found in journal before runtime load",
            )
        })?;
        proptest::prop_assert_eq!(pre_stored.digest, artifact.digest);

        let unused_run = RunId::new(999999);
        let pre_events = journal.events_for_run_full(unused_run)?;
        proptest::prop_assert!(
            pre_events.is_empty(),
            "unused RunId should have no events before load"
        );

        let runtime = Runtime::new(
            NonZeroUsize::MIN,
            ShardConfig {
                command_queue_capacity: 16,
                trace_capacity: 16,
                step_budget_per_tick: 4,
                max_active_runs: 4,
                max_open_gates: 1024,
                policy: RuntimePolicy::Strict,
            },
            StorageRuntimeJournal::shared_strict(Arc::clone(&journal)),
        )?;

        let pre_counters = runtime.counters_snapshot();
        let pre_pending = runtime.pending_boundary_snapshot(8);

        let result = runtime.load_recovery_artifact_and_workflow(
            Arc::clone(&journal),
            artifact.digest,
            RuntimePolicy::Strict,
        );

        proptest::prop_assert!(
            matches!(
                result,
                Err(RuntimeError::Recovery { error })
                    if error == vb_storage::JournalError::ArtifactMalformed.to_string()
            ),
            "assertion failed: {}",
            stringify!(matches!(
                result,
                Err(RuntimeError::Recovery { error })
                    if error == vb_storage::JournalError::ArtifactMalformed.to_string()
            ))
        );

        let post_counters = runtime.counters_snapshot();
        let post_pending = runtime.pending_boundary_snapshot(8);
        proptest::prop_assert_eq!(pre_counters.runs_submitted, post_counters.runs_submitted);
        proptest::prop_assert_eq!(pre_counters.runs_completed, post_counters.runs_completed);
        proptest::prop_assert_eq!(pre_counters.runs_failed, post_counters.runs_failed);
        proptest::prop_assert_eq!(pre_counters.steps_executed, post_counters.steps_executed);
        proptest::prop_assert_eq!(pre_pending, post_pending);

        let post_stored = journal.compiled_ir(artifact.digest)?.ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "artifact missing from journal after failed load",
            )
        })?;
        proptest::prop_assert_eq!(
            pre_stored,
            post_stored,
            "journal compiled_ir record must be unchanged by failed load"
        );
        let post_events = journal.events_for_run_full(unused_run)?;
        proptest::prop_assert_eq!(
            pre_events,
            post_events,
            "unused RunId event list must be unchanged by failed load"
        );
        proptest::prop_assert!(matches!(
            runtime.inspect_run_state(unused_run),
            Err(crate::RuntimeError::RunNotFound)
        ));
        Ok(())
    }

    #[test]
    fn journaled_runtime_loads_journaled_artifact_at_detailed_verifier()
    -> proptest::test_runner::TestCaseResult {
        let tmp = tempfile::tempdir()?;
        let journal = Arc::new(vb_storage::FjallJournal::open(
            tmp.path(),
            Some(vb_storage::FjallConfig::default()),
        )?);

        let artifact = build_honest_journaled_artifact(&journal)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;

        let pre_stored = journal.compiled_ir(artifact.digest)?.ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "artifact not found in journal before runtime load",
            )
        })?;
        proptest::prop_assert_eq!(pre_stored.digest, artifact.digest);

        let unused_run = RunId::new(999998);
        let pre_events = journal.events_for_run_full(unused_run)?;
        proptest::prop_assert!(
            pre_events.is_empty(),
            "unused RunId should have no events before load"
        );

        let expected_workflow = vb_storage::admission::verify_accepted_artifact(&artifact)?;

        let runtime = Runtime::new(
            NonZeroUsize::MIN,
            ShardConfig {
                command_queue_capacity: 16,
                trace_capacity: 16,
                step_budget_per_tick: 4,
                max_active_runs: 4,
                max_open_gates: 1024,
                policy: RuntimePolicy::Journaled,
            },
            StorageRuntimeJournal::shared_journaled(Arc::clone(&journal)),
        )?;

        let pre_counters = runtime.counters_snapshot();
        let pre_pending = runtime.pending_boundary_snapshot(8);

        let result = runtime.load_recovery_artifact_and_workflow(
            Arc::clone(&journal),
            artifact.digest,
            RuntimePolicy::Journaled,
        );
        let RecoveryArtifactWorkflow {
            artifact: loaded_artifact,
            workflow: loaded_workflow,
        } = result?;
        proptest::prop_assert_eq!(
            &loaded_artifact,
            &artifact,
            "loaded artifact must match submitted artifact"
        );
        proptest::prop_assert_eq!(
            loaded_workflow,
            expected_workflow,
            "loaded workflow must match independently verified expected workflow"
        );
        let post_counters = runtime.counters_snapshot();
        let post_pending = runtime.pending_boundary_snapshot(8);
        proptest::prop_assert_eq!(pre_counters.runs_submitted, post_counters.runs_submitted);
        proptest::prop_assert_eq!(pre_counters.runs_completed, post_counters.runs_completed);
        proptest::prop_assert_eq!(pre_counters.runs_failed, post_counters.runs_failed);
        proptest::prop_assert_eq!(pre_counters.steps_executed, post_counters.steps_executed);
        proptest::prop_assert_eq!(pre_pending, post_pending);

        let post_stored = journal.compiled_ir(artifact.digest)?.ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "artifact missing from journal after successful load",
            )
        })?;
        proptest::prop_assert_eq!(
            pre_stored,
            post_stored,
            "journal compiled_ir record must be unchanged by load"
        );
        let post_events = journal.events_for_run_full(unused_run)?;
        proptest::prop_assert_eq!(
            pre_events,
            post_events,
            "unused RunId event list must be unchanged by load"
        );
        proptest::prop_assert!(matches!(
            runtime.inspect_run_state(unused_run),
            Err(crate::RuntimeError::RunNotFound)
        ));
        Ok(())
    }

    #[test]
    fn present_catalog_valid_packed_artifact_passes_detailed_verifier()
    -> proptest::test_runner::TestCaseResult {
        let tmp = tempfile::tempdir()?;
        let journal = Arc::new(vb_storage::FjallJournal::open(
            tmp.path(),
            Some(vb_storage::FjallConfig::default()),
        )?);

        let catalog = vb_storage::executor::ExecutorCatalog::run_registered_conformance()?;
        let artifact = build_honest_strict_artifact(&journal, &catalog)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        let store =
            StorageArtifactStore::with_catalog(Arc::clone(&journal), Some(Arc::new(catalog)));

        let public = verify_stored_artifact(&store, &artifact, Some(RuntimePolicy::Strict));
        let detailed =
            verify_stored_artifact_detailed(&store, &artifact, Some(RuntimePolicy::Strict));
        let public_workflow = public?;
        let detailed_workflow = detailed?;
        proptest::prop_assert_eq!(
            &public_workflow,
            &detailed_workflow,
            "coarse and detailed verification must yield identical workflows"
        );
        proptest::prop_assert_eq!(
            public_workflow.digest(),
            artifact.source_digest,
            "coarse verification digest must match artifact source_digest"
        );
        proptest::prop_assert_eq!(
            detailed_workflow.digest(),
            artifact.source_digest,
            "detailed verification digest must match artifact source_digest"
        );
        Ok(())
    }
}
