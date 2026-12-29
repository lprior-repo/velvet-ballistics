const CALLS: [&str; 2] = ["choice::use_image", "choice::retry_full"];

#[path = "crates/vb_runtime/src/runtime/checkpoint_startup.rs"]
mod checkpoint_startup {
impl Runtime {
    pub fn recover_stored_product_with_checkpoint(
        &self,
        run: RunId,
        mode: CheckpointStartup,
        report: &mut CheckpointReport,
    ) -> RuntimeResult<Product> {
        *report = CheckpointReport::default();
        let max_bytes = match mode {
            CheckpointStartup::Off => {
                return self.recover_product_under(run, PolicyAuthority::Admission);
            }
            CheckpointStartup::On { max_bytes } | CheckpointStartup::Shadow { max_bytes } => {
                max_bytes
            }
        };
        let journal = self.recovery_storage_journal()?;
        let rows = Self::load_recovery_events(journal.as_ref(), run)?;
        let candidate = self.select_checkpoint(&journal, run, &rows, max_bytes, report);
        let shadow = matches!(mode, CheckpointStartup::Shadow { .. });
        if choice::use_image(mode != CheckpointStartup::Off, shadow, candidate.is_some()) {
            if let Some(product) = candidate {
                return Ok(product);
            }
        }
        let full = self.recover_product_from(run, rows, journal, PolicyAuthority::Admission);
        report.shadow_match =
            candidate.map(|image| full.as_ref().is_ok_and(|reference| reference == &image));
        full
    }
    pub fn recover_stored_run_with_checkpoint(
        &mut self,
        run: RunId,
        mode: CheckpointStartup,
        report: &mut CheckpointReport,
    ) -> RuntimeResult<()> {
        *report = CheckpointReport::default();
        if self.shard_for(run)?.knows_run(run) {
            return Err(crate::RuntimeError::RunAlreadyExists);
        }
        let product = self.recover_stored_product_with_checkpoint(run, mode, report)?;
        let attempt = self.install_stored_product(run, product);
        if choice::retry_full(
            matches!(mode, CheckpointStartup::On { .. }),
            report.selected.is_some(),
            matches!(attempt, Ok(Err(_))),
            attempt.is_ok(),
        ) {
            report.rejected.push(CheckpointRejection::Install);
            report.selected = None;
            let full = self.recover_product_under(run, PolicyAuthority::Admission)?;
            return self.install_stored_product(run, full)?;
        }
        attempt?
    }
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
}
}
