#[path = "recovery_product/attempt_kernel.rs"]
mod attempt_kernel;
#[path = "recovery_product/attempts.rs"]
mod attempts;
#[path = "recovery_product/immediate_retry.rs"]
mod immediate_retry;
#[path = "recovery_product/retried_run.rs"]
mod retried_run;
#[path = "recovery_product/run_rows.rs"]
mod run_rows;
use run_rows::{RunFacts, RunRows};
#[path = "recovery_product/recovery_fold.rs"]
mod recovery_fold;
#[path = "recovery_product/run_image.rs"]
mod run_image;
#[path = "recovery_product/stored_rows.rs"]
mod stored_rows;
pub use run_image::RunImage;
use retried_run::RetriedRun;
use crate::recovery::readers::{AdmissionRows, RowsRead, read};

impl Runtime {
    pub fn recover_product(
        &self,
        run: RunId,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        self.recover_product_under(run, PolicyAuthority::Runtime)
    }

    fn recover_product_under(
        &self,
        run: RunId,
        authority: PolicyAuthority,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let fjall_journal = self.recovery_storage_journal()?;
        let events = Self::load_recovery_events(fjall_journal.as_ref(), run)?;
        self.recover_product_from(run, events, fjall_journal, authority)
    }

    /// Everything recovery learns about a run follows from its rows and from the
    /// records they name.
    fn recover_product_from(
        &self,
        run: RunId,
        events: Vec<vb_storage::JournalEvent>,
        fjall_journal: std::sync::Arc<vb_storage::FjallJournal>,
        authority: PolicyAuthority,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let prefix = Self::recovery_prefix_evidence(events)?;
        let policy = authority.policy(self.policy, prefix.admission.policy());
        let recovered = self.load_recovery_artifact_and_workflow(
            std::sync::Arc::clone(&fjall_journal),
            prefix.admission.artifact_digest(),
            policy,
        )?;
        Self::validate_recovery_admission(run, policy, &prefix, &recovered)?;
        let origin =
            crate::recovery::recover_run_budget_origin(&prefix.events, run, &prefix.admission)?;
        if let Some(product) =
            Self::terminal_recovery_product(&fjall_journal, run, &prefix, &recovered, origin)?
        {
            crate::recovery::validate_terminal_budget_origin(&prefix.admission, origin)?;
            return Ok(product);
        }
        self.recover_live_product(fjall_journal.as_ref(), run, prefix, recovered, origin)
    }

    fn recover_live_product(
        &self,
        journal: &vb_storage::FjallJournal,
        run: RunId,
        mut prefix: RecoveryPrefixEvidence,
        recovered: RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        prefix.run_started_millis = crate::recovery::validate_recovered_lifetime_at_wall_clock(
            Some(&prefix.admission),
            origin,
        )?;
        self.shard_for(run)?
            .validate_secret_presence(&recovered.workflow)?;
        let retained_inputs = crate::recovery::load_retained_inputs_for_recovery(
            &prefix.admissions,
            journal,
            &recovered.artifact,
            &recovered.workflow,
            run,
        )?;
        self.build_runtime_recovery_product(run, prefix, recovered, retained_inputs)
    }

    fn recovery_storage_journal(&self) -> RuntimeResult<std::sync::Arc<vb_storage::FjallJournal>> {
        self.journal
            .storage_journal()
            .ok_or(RuntimeError::RecoveryNotAvailable)
    }

    fn recovery_prefix_evidence(
        events: Vec<vb_storage::JournalEvent>,
    ) -> RuntimeResult<RecoveryPrefixEvidence> {
        let (workflow_digest, next_seq) = Self::recovery_prefix_identity(&events)?;
        let admissions = read(AdmissionRows::default(), &events);
        let admission =
            admissions
                .admission()
                .ok_or(RuntimeError::RecoveryCannotResume {
                    reason: String::from("admission_missing"),
                })?;
        Ok(RecoveryPrefixEvidence {
            events,
            admissions,
            admission,
            workflow_digest,
            next_seq,
            run_started_millis: None,
            timer_rows_replayed: false,
        })
    }

    fn recovery_prefix_identity(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<(WorkflowDigest, vb_storage::EventSeq)> {
        if events.is_empty() {
            return Self::empty_recovery_prefix_identity(events);
        }
        Self::durable_recovery_prefix_identity(events)
    }

    fn empty_recovery_prefix_identity(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<(WorkflowDigest, vb_storage::EventSeq)> {
        let seed = Self::recover_frame_seed_from_events(events)?;
        Ok((
            Self::recovery_workflow_digest(&seed)?,
            Self::next_recovery_sequence(&seed.summary())?,
        ))
    }

    fn durable_recovery_prefix_identity(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<(WorkflowDigest, vb_storage::EventSeq)> {
        let rows = read(RowsRead::default(), events);
        Ok((rows.workflow()?, rows.next_seq()?))
    }

    #[cfg(test)]
    pub(crate) fn place_behind(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<vb_storage::EventSeq> {
        read(RowsRead::default(), events).next_seq()
    }

    fn load_recovery_events(
        journal: &vb_storage::FjallJournal,
        run: RunId,
    ) -> RuntimeResult<Vec<vb_storage::JournalEvent>> {
        journal
            .events_for_run_full(run)
            .map_err(RuntimeError::from_recovery_read)
    }

    fn recover_frame_seed_from_events(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<vb_storage::recovery::RecoveryFrameSeedProduct> {
        vb_storage::recovery::recover_runtime_frame_seed_from_events(events).map_err(|error| {
            RuntimeError::Recovery {
                error: error.to_string(),
            }
        })
    }

    fn recovery_workflow_digest(
        seed: &vb_storage::recovery::RecoveryFrameSeedProduct,
    ) -> RuntimeResult<WorkflowDigest> {
        seed.summary()
            .workflow
            .ok_or(RuntimeError::RecoveryCannotResume {
                reason: String::from("workflow_digest_missing_from_recovery_summary"),
            })
    }

    fn next_recovery_sequence(
        summary: &vb_storage::recovery::RecoveryRuntimeSummary,
    ) -> RuntimeResult<vb_storage::EventSeq> {
        summary
            .last_seq
            .get()
            .checked_add(1)
            .map(vb_storage::EventSeq::new)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }

    fn validate_recovery_admission(
        run: RunId,
        runtime_policy: vb_core::RuntimePolicy,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
    ) -> RuntimeResult<()> {
        crate::recovery::validate_recovered_admission_evidence(
            crate::recovery::RecoveredAdmissionEvidence {
                context: crate::recovery::RecoveredAdmissionContext {
                    run,
                    expected_workflow: prefix.workflow_digest,
                    runtime_policy,
                },
                admission: &prefix.admission,
                artifact: &recovered.artifact,
                workflow: &recovered.workflow,
            },
        )
    }

    fn build_runtime_recovery_product(
        &self,
        run: RunId,
        prefix: RecoveryPrefixEvidence,
        recovered: RecoveryArtifactWorkflow,
        retained_inputs: crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let expected = action_abis(&recovered)?;
        let facts = prefix.facts(run, &recovered, prefix.run_started_millis, &expected);
        let rows = RunRows::read(&prefix.events, &facts);
        self.product_from_rows(run, prefix, rows, &recovered, retained_inputs, None)
    }

    /// `replayed`: a replay of all rows that ran beside their readers. Without it the rows
    /// themselves are replayed here, or summed up where no replay follows them.
    fn product_from_rows(
        &self,
        run: RunId,
        mut prefix: RecoveryPrefixEvidence,
        rows: RunRows,
        recovered: &RecoveryArtifactWorkflow,
        retained_inputs: crate::recovery::RecoveredRetainedInputs,
        replayed: Option<RuntimeResult<RecoveredSeedEvidence>>,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let retried = rows.retried_run()?;
        if let Some(Err(refusal)) = &replayed {
            return Err(refusal.clone());
        }
        prefix.timer_rows_replayed = replayed.is_some()
            || Self::replay_rows_before_timer(
                &prefix,
                &rows,
                &recovered.workflow,
                &retained_inputs,
                retried.as_ref(),
            )?;
        let source = match self.retry_timer_recovery_product(run, &prefix, &rows, recovered)? {
            retry_recovery::TimerRecovery::Product(product) => return Ok(product),
            timer => SeedSource::after(timer, retried.as_ref(), replayed),
        };
        rows.validate_attempts(&recovered.workflow, &retained_inputs)?;
        let evidence = source.evidence(&prefix.events, &recovered.workflow, &retained_inputs)?;
        self.product_from_evidence(run, prefix, rows, recovered, retained_inputs, evidence)
    }

    fn product_from_evidence(
        &self,
        run: RunId,
        prefix: RecoveryPrefixEvidence,
        rows: RunRows,
        recovered: &RecoveryArtifactWorkflow,
        retained_inputs: crate::recovery::RecoveredRetainedInputs,
        evidence: RecoveredSeedEvidence,
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let (evidence, boundary) =
            Self::recovered_boundary(evidence, &rows, &recovered.workflow)?;
        self.validate_registered_recovery(&recovered.artifact, boundary)?;
        let mut product = Self::product_from_recovered_seed(
            run, prefix, rows, evidence, boundary, retained_inputs,
        )?;
        if let crate::recovery::RuntimeRecoveryProduct::Resumable(resumable) = &mut product {
            resumable.materialize_source_store(&recovered.workflow)?;
        }
        Ok(product)
    }

    /// The summary cannot follow an operator retry or an immediate retry before
    /// a pending timer. A replay of those rows then stands in for it.
    fn replay_rows_before_timer(
        prefix: &RecoveryPrefixEvidence,
        read: &RunRows,
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
        retried: Option<&RetriedRun>,
    ) -> RuntimeResult<bool> {
        use vb_storage::recovery::replay::summary::derive::recover_checkpoint_prefix_summary;
        let Some(rows) = retry_recovery::rows_before_timer(prefix, read) else {
            return Ok(false);
        };
        if let Some(retried) = retried {
            return retried.replay(rows, workflow, inputs).map(|_| true);
        }
        if recover_checkpoint_prefix_summary(rows, workflow).is_ok() {
            return Ok(false);
        }
        Ok(vb_storage::recovery::replay_owned_for_each(
            rows,
            workflow,
            inputs.initial_inputs(),
            inputs.store_checkpoint().as_ref(),
        )
        .is_ok_and(|replay| replay.is_some()))
    }

    fn recovered_boundary(
        mut evidence: RecoveredSeedEvidence,
        rows: &RunRows,
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<(RecoveredSeedEvidence, crate::recovery::RecoveredRunBoundary)> {
        let boundary = Self::recovered_boundary_from_rows(&evidence.seed, rows, workflow)?;
        if evidence.complete_frame.is_none() {
            evidence.summary_counters =
                crate::recovery::RecoveredFrameCounters::of(&rows.charge, workflow)?;
        }
        attempts::validate_pending_action_capacity(
            boundary,
            workflow,
            evidence.complete_frame.as_ref(),
        )?;
        Ok((evidence, boundary))
    }
}

/// What a live run's state is recovered from.
enum SeedSource<'a> {
    Any,
    /// The step of this ticket ran before, so only a replay may dispatch it.
    Owned(vb_core::ActionTicket),
    Retried(&'a RetriedRun),
    /// A replay of all rows that ran beside their readers, and the attempt that it reached.
    Beside(Box<RuntimeResult<RecoveredSeedEvidence>>, NonZeroU16),
}

impl<'a> SeedSource<'a> {
    fn after(
        timer: retry_recovery::TimerRecovery,
        retried: Option<&'a RetriedRun>,
        replayed: Option<RuntimeResult<RecoveredSeedEvidence>>,
    ) -> Self {
        if let Some(replayed) = replayed {
            let attempt = retried.map_or(NonZeroU16::MIN, RetriedRun::attempt);
            return Self::Beside(Box::new(replayed), attempt);
        }
        match (retried, timer) {
            (Some(retried), _) => Self::Retried(retried),
            (None, retry_recovery::TimerRecovery::LaterInvocation(ticket)) => Self::Owned(ticket),
            (None, _) => Self::Any,
        }
    }

    fn evidence(
        self,
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<RecoveredSeedEvidence> {
        match self {
            Self::Any => Runtime::recover_seed_evidence(events, workflow, inputs),
            Self::Retried(run) => run.replay(events, workflow, inputs),
            Self::Beside(replayed, run_attempt) => Ok(RecoveredSeedEvidence {
                run_attempt,
                ..(*replayed)?
            }),
            Self::Owned(ticket) => Runtime::recover_owned_seed_evidence(events, workflow, inputs)?
                .ok_or_else(|| RuntimeError::Recovery {
                    error: vb_storage::recovery::RecoveryError::NonIdempotentActionBlocked {
                        action: ticket.action,
                        step: ticket.step,
                    }
                    .to_string(),
                }),
        }
    }
}

impl RecoveryPrefixEvidence {
    const fn facts<'a>(
        &'a self,
        run: RunId,
        recovered: &'a RecoveryArtifactWorkflow,
        origin: Option<u64>,
        action_abis: &'a [(vb_core::ActionId, WorkflowDigest)],
    ) -> RunFacts<'a> {
        RunFacts {
            run,
            admission: &self.admission,
            workflow_digest: self.workflow_digest,
            origin,
            recovered,
            action_abis,
        }
    }
}

fn action_abis(
    recovered: &RecoveryArtifactWorkflow,
) -> RuntimeResult<Box<[(vb_core::ActionId, WorkflowDigest)]>> {
    crate::recovery::action_abi_digests_from_contracts(&recovered.artifact.action_contracts)
}

impl Runtime {
    fn terminal_recovery_product(
        journal: &vb_storage::FjallJournal,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<Option<crate::recovery::RuntimeRecoveryProduct>> {
        use vb_storage::recovery::{
            RecoveryError, replay::summary::apply::summarize_with_workflow,
        };
        let events = prefix.events.as_slice();
        if !crate::recovery::run_is_currently_terminal(events) {
            return Ok(None);
        }
        let summary = match summarize_with_workflow(events, &recovered.workflow) {
            Ok(hydration) => hydration.summary(),
            Err(RecoveryError::NonIdempotentActionBlocked { .. })
                if retried_run::was_retried(events) =>
            {
                Self::retried_terminal_summary(journal, run, prefix, recovered, origin)?
            }
            Err(blocked @ RecoveryError::NonIdempotentActionBlocked { action, step })
                if finished_after_retry(events, &recovered.workflow, action, step) =>
            {
                let rows = terminal_rows(run, prefix, recovered, origin)?;
                let inputs = terminal_inputs(journal, run, prefix, recovered)?;
                rows.immediate.validate(&recovered.workflow)?;
                rows.run_attempts.validate(&recovered.workflow, &inputs)?;
                Self::recover_owned_seed_evidence(events, &recovered.workflow, &inputs)?
                    .ok_or_else(|| RuntimeError::Recovery {
                        error: blocked.to_string(),
                    })?
                    .seed
                    .summary()
            }
            Err(error) => {
                return Err(RuntimeError::Recovery {
                    error: error.to_string(),
                });
            }
        };
        Ok(Some(
            crate::recovery::RuntimeRecoveryProduct::cannot_resume_terminal(summary),
        ))
    }

    fn retried_terminal_summary(
        journal: &vb_storage::FjallJournal,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<vb_storage::recovery::RecoveryRuntimeSummary> {
        let rows = terminal_rows(run, prefix, recovered, origin)?;
        let inputs = terminal_inputs(journal, run, prefix, recovered)?;
        let settled = retried_run::settled_rows(&prefix.events);
        let _replayed = match rows.retried.prove()? {
            Some(retried) => retried.replay(settled, &recovered.workflow, &inputs)?,
            // Every failed run ends in a checkpoint, used or not.
            None => Self::recover_owned_seed_evidence(settled, &recovered.workflow, &inputs)?
                .ok_or(RuntimeError::InvalidRecoveryHydration)?,
        };
        Ok(rows.counts.summary())
    }
}

/// The readings of a run that is over, if its tickets were made for its actions.
fn terminal_rows(
    run: RunId,
    prefix: &RecoveryPrefixEvidence,
    recovered: &RecoveryArtifactWorkflow,
    origin: Option<u64>,
) -> RuntimeResult<RunRows> {
    let expected = action_abis(recovered)?;
    let facts = prefix.facts(run, recovered, origin, &expected);
    let rows = RunRows::read(&prefix.events, &facts);
    rows.abi.verdict()?;
    Ok(rows)
}

fn terminal_inputs(
    journal: &vb_storage::FjallJournal,
    run: RunId,
    prefix: &RecoveryPrefixEvidence,
    recovered: &RecoveryArtifactWorkflow,
) -> RuntimeResult<crate::recovery::RecoveredRetainedInputs> {
    crate::recovery::load_retained_inputs_for_recovery(
        &prefix.admissions,
        journal,
        &recovered.artifact,
        &recovered.workflow,
        run,
    )
}

fn finished_after_retry(
    events: &[vb_storage::JournalEvent],
    workflow: &CompiledWorkflow,
    action: vb_core::ActionId,
    step: vb_core::StepIdx,
) -> bool {
    use vb_storage::JournalEvent as E;
    let Some(policy) = workflow.node(step).and_then(|node| node.retry) else {
        return false;
    };
    matches!(events.last(), Some(E::RunFinished { .. }))
        && events.iter().any(|event| match event {
            E::RetryTimerScheduled { timer, .. } if policy.delay_ms > 0 => {
                (timer.failed_ticket.action, timer.failed_ticket.step) == (action, step)
            }
            E::ActionScheduledTicket { ticket, .. } if policy.delay_ms == 0 => {
                ticket.attempt > 1 && (ticket.action, ticket.step) == (action, step)
            }
            _ => false,
        })
}
