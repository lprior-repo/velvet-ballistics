#[derive(Debug, Clone, Copy)]
struct SubmitOptions {
    tenant: Option<vb_core::ids::TenantId>,
    lifetime_cap: Option<std::num::NonZeroU64>,
    persist_header: bool,
}

impl SubmitOptions {
    const fn persist(tenant: Option<vb_core::ids::TenantId>) -> Self {
        Self {
            tenant,
            lifetime_cap: None,
            persist_header: true,
        }
    }

    const fn pre_persisted() -> Self {
        Self {
            tenant: None,
            lifetime_cap: None,
            persist_header: false,
        }
    }
}

mod submit_phases {
    include!("submit_phases.rs");
}

impl Shard {
    fn is_volatile_admission(&self) -> bool {
        self.journal.durability_profile() == Some(vb_storage::DurabilityProfile::Volatile)
            && self.journal.storage_journal().is_none()
    }

    fn check_submission_identity(&self, run: RunId, options: SubmitOptions) -> RuntimeResult<()> {
        if self.run_state_contains(run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        // Volatile cancellation permits local ID reuse.
        if self.is_volatile_admission() {
            return Ok(());
        }
        if self.terminal_runs_contains(run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        // A pre-persisted activation consumes its own existing prefix.
        if options.persist_header {
            self.require_unused_journal_id(run)?;
        }
        Ok(())
    }

    fn require_unused_journal_id(&self, run: RunId) -> RuntimeResult<()> {
        // Check the queue first: a concurrent drain can move the prefix from
        // pending to storage, but cannot move it in the opposite direction.
        if self.journal.pending_high_water_for_run(run)?.is_some() {
            return Err(RuntimeError::RunAlreadyExists);
        }
        if let Some(journal) = self.journal.storage_journal()
            && (journal.run_header(run)?.is_some()
                || journal
                    .get_event_bytes(run, vb_storage::EventSeq::ZERO)?
                    .is_some())
        {
            return Err(RuntimeError::RunAlreadyExists);
        }
        Ok(())
    }
}
