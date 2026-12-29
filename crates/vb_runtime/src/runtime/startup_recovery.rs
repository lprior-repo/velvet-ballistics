#[path = "checkpoint_startup.rs"]
mod checkpoint_startup;
pub use checkpoint_startup::{CheckpointRejection, CheckpointReport, CheckpointStartup};
use vb_core::RuntimePolicy;

/// Whose durability policy a stored run is recovered under.
#[derive(Clone, Copy)]
enum PolicyAuthority {
    /// This runtime's own. A run admitted under another policy is refused.
    Runtime,
    /// The one the run was admitted under, when that policy is durable.
    Admission,
}

impl PolicyAuthority {
    const fn policy(self, runtime: RuntimePolicy, admitted: RuntimePolicy) -> RuntimePolicy {
        match (self, admitted) {
            (Self::Admission, RuntimePolicy::Strict | RuntimePolicy::Journaled) => admitted,
            _ => runtime,
        }
    }
}

/// How many runs and open gates the engine holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct RuntimeOccupancy {
    pub runs: usize,
    pub gates: usize,
}

impl Runtime {
    /// Recovers one stored run at once, without the command queue, so that an
    /// error can only concern this run. A refused run leaves nothing behind in
    /// the engine. The run keeps the durability policy it was admitted under.
    pub fn recover_stored_run(&mut self, run: RunId) -> RuntimeResult<()> {
        self.recover_stored_run_with_checkpoint(
            run,
            CheckpointStartup::Off,
            &mut CheckpointReport::default(),
        )
    }

    pub fn recover_stored_run_with_checkpoint(
        &mut self,
        run: RunId,
        mode: CheckpointStartup,
        report: &mut CheckpointReport,
    ) -> RuntimeResult<()> {
        *report = CheckpointReport::default();
        if self.shard_for(run)?.knows_run(run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        let product = self.recover_stored_product_with_checkpoint(run, mode, report)?;
        let result = self.install_stored_product(run, product)?;
        if result.is_err()
            && matches!(mode, CheckpointStartup::On { .. })
            && report.selected.is_some()
        {
            report.rejected.push(CheckpointRejection::Install);
            report.selected = None;
            let full = self.recover_product_under(run, PolicyAuthority::Admission)?;
            return self.install_stored_product(run, full)?;
        }
        result
    }

    // Only a clean refusal can be retried. A cleanup failure must propagate
    // immediately rather than installing a second command over partial state.
    fn install_stored_product(
        &mut self,
        run: RunId,
        product: crate::recovery::RuntimeRecoveryProduct,
    ) -> RuntimeResult<RuntimeResult<()>> {
        let crate::recovery::RuntimeRecoveryProduct::Resumable(product) = product else {
            return Ok(Err(Self::rejected_recovery_product_error(product)));
        };
        let command = match self.recover_command(*product, PolicyAuthority::Admission) {
            Ok(command) => command,
            Err(error) => return Ok(Err(error)),
        };
        let shard = self.shard_for_mut(run)?;
        let recovered = shard.handle_recover(command);
        if recovered.is_err() {
            shard.forget_refused_run(run)?;
        }
        Ok(recovered)
    }

    /// Whether the shard of this run can hold one more run.
    pub fn has_place_for(&self, run: RunId) -> RuntimeResult<bool> {
        let shard = self.shard_for(run)?;
        Ok(crate::shard::run_table::has_room(
            shard.active_run_count(),
            shard.max_active_runs,
        ))
    }

    #[must_use]
    pub fn occupancy(&self) -> RuntimeOccupancy {
        self.shards
            .iter()
            .fold(RuntimeOccupancy::default(), |held, shard| {
                let gates = shard
                    .open_gates
                    .len()
                    .saturating_add(shard.bound_open_gates.len());
                RuntimeOccupancy {
                    runs: held.runs.saturating_add(shard.active_run_count()),
                    gates: held.gates.saturating_add(gates),
                }
            })
    }
}
