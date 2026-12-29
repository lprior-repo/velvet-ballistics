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
#[path = "recovery_product/prefix.rs"]
mod prefix;
#[path = "recovery_product/seed_source.rs"]
mod seed_source;
#[path = "recovery_product/terminal.rs"]
mod terminal;
use seed_source::SeedSource;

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
        Self::prepare_timer_replay(
            &mut prefix,
            &rows,
            &recovered.workflow,
            &retained_inputs,
            retried.as_ref(),
            &replayed,
        )?;
        let source = match self.retry_timer_recovery_product(run, &prefix, &rows, recovered)? {
            retry_recovery::TimerRecovery::Product(product) => return Ok(product),
            timer => SeedSource::after(timer, retried.as_ref(), replayed),
        };
        rows.validate_attempts(&recovered.workflow, &retained_inputs)?;
        let evidence = source.evidence(&prefix.events, &recovered.workflow, &retained_inputs)?;
        self.product_from_evidence(run, prefix, rows, recovered, retained_inputs, evidence)
    }

    fn prepare_timer_replay(
        prefix: &mut RecoveryPrefixEvidence,
        rows: &RunRows,
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
        retried: Option<&RetriedRun>,
        replayed: &Option<RuntimeResult<RecoveredSeedEvidence>>,
    ) -> RuntimeResult<()> {
        if let Some(Err(refusal)) = replayed {
            return Err(refusal.clone());
        }
        prefix.timer_rows_replayed = replayed.is_some()
            || Self::replay_rows_before_timer(prefix, rows, workflow, inputs, retried)?;
        Ok(())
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
