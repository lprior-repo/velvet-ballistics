#[path = "recovery_seed/owned.rs"]
mod owned;
#[path = "recovery_seed/product.rs"]
mod product;
use product::{nonresumable_product, replay_store, resumable_components, resumable_parts};

impl Runtime {
    fn recover_seed_evidence(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<RecoveredSeedEvidence> {
        if let Some(evidence) =
            Self::recover_owned_seed_evidence(events, workflow, retained_inputs)?
        {
            return Ok(evidence);
        }
        if let Some(evidence) =
            Self::recover_scalar_input_success(events, workflow, retained_inputs)?
        {
            return Ok(evidence);
        }
        if let Some(evidence) = Self::recover_complete_scalar_seed(events, workflow)? {
            return Ok(evidence);
        }
        if let Some(evidence) = Self::recover_between_steps(events, workflow, retained_inputs)? {
            return Ok(evidence);
        }
        let seed = Self::recover_summary_seed(events, workflow, retained_inputs)?;
        Ok(RecoveredSeedEvidence {
            seed,
            complete_frame: None,
            summary_counters: None,
            run_attempt: NonZeroU16::MIN,
            recovered_store: None,
        })
    }

    fn recover_complete_scalar_seed(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<Option<RecoveredSeedEvidence>> {
        vb_storage::recovery::complete_scalar::replay_complete_scalar(events, workflow)
            .map(|result| {
                result.map(|replay| {
                    RecoveredSeedEvidence::replayed(
                        replay.seed().clone(),
                        replay.into_frame(),
                        None,
                    )
                })
            })
            .map_err(|error| RuntimeError::Recovery {
                error: error.to_string(),
            })
    }

    fn recover_scalar_input_success(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        retained: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<Option<RecoveredSeedEvidence>> {
        if retained.store().is_some() {
            return Ok(None);
        }
        vb_storage::recovery::complete_scalar::replay_scalar_success_with_inputs(
            events,
            workflow,
            retained.initial_inputs(),
        )
        .map(|result| {
            result.map(|replay| RecoveredSeedEvidence {
                seed: replay.seed().clone(),
                complete_frame: Some(replay.into_frame()),
                summary_counters: None,
                run_attempt: NonZeroU16::MIN,
                recovered_store: None,
            })
        })
        .map_err(|error| RuntimeError::Recovery {
            error: error.to_string(),
        })
    }

    fn recover_summary_seed(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        retained: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<vb_storage::recovery::RecoveryFrameSeedProduct> {
        let mut seed = vb_storage::recovery::RecoveryFrameSeedBuilder::new()
            .with_workflow(workflow)
            .with_verified_inputs(retained.initial_inputs(), retained.store())
            .build(events)
            .map_err(|error| RuntimeError::Recovery {
                error: error.to_string(),
            })?;
        crate::recovery::mark_handled_failures(&mut seed, events, workflow);
        let repaired = crate::recovery::restore_routed_action_failure(&mut seed, events, workflow)
            .map_err(|error| RuntimeError::Recovery {
                error: error.to_string(),
            })?;
        if !repaired {
            crate::recovery::restore_completed_step_continuation(&mut seed, events, workflow);
        }
        Ok(vb_storage::recovery::RecoveryFrameSeedProduct::from_seed(
            seed,
        ))
    }

    fn recovered_boundary_from_events(
        seed: &vb_storage::recovery::RecoveryFrameSeedProduct,
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        expected: &[(vb_core::ActionId, WorkflowDigest)],
    ) -> RuntimeResult<crate::recovery::RecoveredRunBoundary> {
        let pending_action = crate::recovery::pending_action_ticket_from_events(
            seed.seed(),
            events,
            workflow,
            expected,
        )?;
        Ok(crate::recovery::recovered_run_boundary_from_seed(
            seed.seed(),
            pending_action,
            workflow,
            events,
        ))
    }

    fn product_from_recovered_seed(
        run: RunId,
        prefix: RecoveryPrefixEvidence,
        evidence: RecoveredSeedEvidence,
        boundary: crate::recovery::RecoveredRunBoundary,
        retained_inputs: crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let context = RecoveredSeedProductContext {
            run,
            prefix,
            seed: evidence.seed,
            boundary,
            complete_frame: evidence.complete_frame,
            summary_counters: evidence.summary_counters,
            run_attempt: evidence.run_attempt,
            recovered_store: evidence.recovered_store,
        };
        Self::product_from_recovered_context(context, &retained_inputs)
    }

    fn product_from_recovered_context(
        context: RecoveredSeedProductContext,
        retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let replay_store = replay_store(&context)?;
        let store = replay_store.as_ref().or_else(|| retained_inputs.store());
        if let Some(product) = nonresumable_product(&context, retained_inputs, store) {
            return Ok(product);
        }
        Self::resumable_product_from_recovered_context(context, retained_inputs, store)
    }

    fn resumable_product_from_recovered_context(
        mut context: RecoveredSeedProductContext,
        retained_inputs: &crate::recovery::RecoveredRetainedInputs,
        store: Option<&vb_core::value_store::ValueStore>,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        if let Some(reason) = Self::unsupported_frame_reason(&context) {
            return Ok(
                crate::recovery::RuntimeRecoveryProduct::cannot_resume_with_reason(
                    context.seed.summary(),
                    reason,
                ),
            );
        }
        let components = resumable_components(&mut context, retained_inputs, store)?;
        let parts = resumable_parts(context, retained_inputs, components)?;
        Ok(crate::recovery::RuntimeRecoveryProduct::resumable(
            crate::recovery::ResumableRecoveryProduct::new(parts),
        ))
    }

    fn unsupported_frame_reason(context: &RecoveredSeedProductContext) -> Option<&'static str> {
        if product::missing_step_successor(context) {
            return Some("missing_step_successor");
        }
        if context.complete_frame.is_none() && context.summary_counters.is_none() {
            return Some("execution_accounting_unproven");
        }
        let proven = context.run_attempt.get();
        let started = |event: &vb_storage::JournalEvent| matches!(event, vb_storage::JournalEvent::StepStarted { attempt, .. } if *attempt > proven);
        context
            .prefix
            .events
            .iter()
            .any(started)
            .then_some("run_attempt_restore_unproven")
    }

    fn hydrate_recovered_collect_states(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<crate::primitives::collect::CollectStates> {
        crate::primitives::collect::hydrate_collect_states_from_recovered_journal(events).map_err(
            |_| RuntimeError::RecoveryCannotResume {
                reason: String::from("collect_states_missing"),
            },
        )
    }

    fn enqueue_recovered_product(
        &self,
        product: crate::recovery::ResumableRecoveryProduct,
    ) -> RuntimeResult<()> {
        let run = product.run_id();
        let command = self.recover_command(product, PolicyAuthority::Runtime)?;
        self.shard_for(run)?.enqueue(ShardCommand::Recover {
            command: Box::new(command),
        })
    }

    fn recover_command(
        &self,
        product: crate::recovery::ResumableRecoveryProduct,
        authority: PolicyAuthority,
    ) -> RuntimeResult<crate::shard::types::RecoverRunCommand> {
        let mut command = product.into_recover_command();
        let admitted = command.admitted_policy().unwrap_or(self.policy);
        let policy = authority.policy(self.policy, admitted);
        command.policy = Some(policy);
        if command.retry_checkpoint.is_none() {
            let recovered = self.load_recovery_artifact_and_workflow(
                self.recovery_storage_journal()?,
                command.artifact_digest,
                policy,
            )?;
            if recovered.workflow.digest() != command.workflow_digest {
                return Err(RuntimeError::Recovery {
                    error: String::from("recovery workflow identity mismatch"),
                });
            }
            self.shard_for(command.run)?
                .initialize_secret_frame(&recovered.workflow, &mut command.frame)?;
        }
        Ok(command)
    }

    fn load_recovery_artifact_and_workflow(
        &self,
        journal: std::sync::Arc<vb_storage::FjallJournal>,
        artifact_digest: WorkflowDigest,
        policy: RuntimePolicy,
    ) -> RuntimeResult<RecoveryArtifactWorkflow> {
        let store = crate::admission::StorageArtifactStore::with_catalog(
            journal,
            self.journal.executor_catalog(),
        );
        let artifact = load_recovery_artifact(&store, artifact_digest)?;
        let workflow = verify_recovery_artifact(&store, &artifact, policy)?;
        Ok(RecoveryArtifactWorkflow { artifact, workflow })
    }
}

fn load_recovery_artifact(
    store: &dyn crate::admission::AcceptedArtifactStore,
    artifact_digest: WorkflowDigest,
) -> RuntimeResult<vb_storage::AcceptedArtifact> {
    store
        .load_accepted_artifact(artifact_digest)
        .map_err(|error| match error {
            crate::admission::ArtifactEnvelopeError::StoreUnreadable { source, .. } => {
                source.into()
            }
            crate::admission::ArtifactEnvelopeError::ArtifactNotFound { .. } => {
                RuntimeError::RecoveryCannotResume {
                    reason: String::from("artifact_missing"),
                }
            }
            refused @ crate::admission::ArtifactEnvelopeError::PlanRefused { .. } => {
                RuntimeError::RecoveryCannotResume {
                    reason: refused.to_string(),
                }
            }
            _ => RuntimeError::RecoveryCannotResume {
                reason: String::from("artifact_decode_failed"),
            },
        })
}

fn verify_recovery_artifact(
    store: &dyn crate::admission::AcceptedArtifactStore,
    artifact: &vb_storage::AcceptedArtifact,
    policy: vb_core::RuntimePolicy,
) -> RuntimeResult<CompiledWorkflow> {
    crate::admission::verify_stored_artifact_detailed(store, artifact, Some(policy)).map_err(
        |error| RuntimeError::Recovery {
            error: error.to_string(),
        },
    )
}
