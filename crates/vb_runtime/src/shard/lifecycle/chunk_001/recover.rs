mod recover_phases {
    use super::*;
    use crate::recovery::{RecoveredAdmissionContext, RecoveredRunBoundary};
    use crate::shard::types::{RecoverRunCommand, RecoveredAdmissionKind, RegisteredExecutionMode};
    use vb_core::WorkflowDigest;
    use vb_storage::AcceptedArtifact;

    include!("recover_state.rs");

    struct VerifiedWorkflow {
        artifact: AcceptedArtifact,
        workflow: CompiledWorkflow,
    }

    impl VerifiedWorkflow {
        #[cold]
        fn load(shard: &Shard, command: &RecoverRunCommand) -> RuntimeResult<Self> {
            let artifact = shard.load_recovery_artifact(command.artifact_digest)?;
            let workflow = crate::admission::verify_stored_artifact_detailed(
                shard.artifact_store.as_ref(),
                &artifact,
                Some(command.policy.unwrap_or(shard.policy)),
            )
            .map_err(|error| RuntimeError::Recovery {
                error: error.to_string(),
            })?;
            let expected = command.workflow_digest;
            if workflow.digest() != expected {
                return Err(RuntimeError::Recovery {
                    error: format!(
                        "workflow digest mismatch: expected {expected:?}, got {:?}",
                        workflow.digest()
                    ),
                });
            }
            Ok(Self { artifact, workflow })
        }

        fn validate_authority(
            &self,
            shard: &Shard,
            command: &RecoverRunCommand,
        ) -> RuntimeResult<Option<u64>> {
            let context = || RecoveredAdmissionContext {
                run: command.run,
                expected_workflow: command.workflow_digest,
                runtime_policy: command.policy.unwrap_or(shard.policy),
            };
            let historical = self.validate_admission(&command.admission, context())?;
            let checkpoint = command.retry_checkpoint.as_ref();
            recovered_admission::validate_retry_checkpoint(
                checkpoint,
                context(),
                &self.artifact,
                &self.workflow,
            )?;
            let origin = command
                .run_started_millis
                .or_else(|| checkpoint.and_then(|value| value.run_started_millis));
            crate::recovery::validate_recovered_lifetime_at_wall_clock(Some(historical), origin)
        }

        fn validate_admission<'a>(
            &self,
            admission: &'a RecoveredAdmissionKind,
            context: RecoveredAdmissionContext,
        ) -> RuntimeResult<&'a crate::admission::RunAdmission> {
            recovered_admission::validate_recovered_admission(
                admission,
                context,
                &self.artifact,
                &self.workflow,
            )
        }

        fn validate_secrets(
            &self,
            shard: &Shard,
            command: &RecoverRunCommand,
        ) -> RuntimeResult<()> {
            shard.validate_secret_presence(&self.workflow)?;
            if command.retry_checkpoint.is_none() {
                vb_core::workflow::source_metadata::secrets::validate_runtime_roots(
                    &self.workflow,
                    &command.frame.initialized_slots()?,
                )?;
            }
            Ok(())
        }
    }

    impl Shard {
        pub(crate) fn handle_recover(&mut self, command: RecoverRunCommand) -> RuntimeResult<()> {
            if self.owns_run(command.run) {
                return Err(RuntimeError::RunAlreadyExists);
            }
            let run = command.run;
            let Some(position) = self.run_aggregate.terminal_position(run) else {
                return self.restore_and_resume_unowned_recovery(command);
            };
            let withheld = self
                .control
                .retry_withheld
                .get_full(&run)
                .map(|(at, _, reason)| (at, *reason));
            let Err(error) = self.restore_and_resume_unowned_recovery(command) else {
                return Ok(());
            };
            if self.terminal_runs_contains(run) {
                return Err(error);
            }
            match self.restore_refused_terminal(run, position, withheld) {
                Ok(()) => Err(error),
                Err(failure) => Err(RuntimeError::rollback_failed(
                    "terminal_recovery",
                    error,
                    failure,
                )),
            }
        }

        fn restore_refused_terminal(
            &mut self,
            run: RunId,
            position: usize,
            withheld: Option<(usize, crate::shard::RetryWithheld)>,
        ) -> RuntimeResult<()> {
            // Cleanup skips terminal ids, so undo the partial install first.
            let cleanup = self.forget_refused_run(run);
            self.run_aggregate.restore_terminal_position(run, position);
            if let Some((at, reason)) = withheld {
                let reasons = &mut self.control.retry_withheld;
                let _previous = reasons.shift_insert(at.min(reasons.len()), run, reason);
            }
            cleanup
        }

        // A cancel or kill can commit between reading the journal and dispatching
        // Recover. Only a still-current operator retry may replace a terminal run.
        fn check_terminal_recovery(&self, command: &RecoverRunCommand) -> RuntimeResult<()> {
            if !self.terminal_runs_contains(command.run) {
                return Ok(());
            }
            if command.retry_checkpoint.is_none()
                || command.boundary.kind() != RecoveredRunBoundaryKind::None
            {
                return Err(RuntimeError::RunAlreadyExists);
            }
            let journal = self
                .journal
                .storage_journal()
                .ok_or(RuntimeError::RecoveryNotAvailable)?;
            if journal
                .get_event_bytes(command.run, command.next_seq)?
                .is_some()
            {
                return Err(RuntimeError::RunAlreadyExists);
            }
            Ok(())
        }

        fn restore_recovered_continuation(
            &mut self,
            mut command: RecoverRunCommand,
        ) -> RuntimeResult<(Continuation, RunState)> {
            let verified = VerifiedWorkflow::load(self, &command)?;
            self.check_terminal_recovery(&command)?;
            let origin = verified.validate_authority(self, &command)?;
            verified.validate_secrets(self, &command)?;
            let timer =
                self.recovered_retry_timer(command.boundary, command.retry_checkpoint.as_ref())?;
            let store = recovery_store::restore(
                command.restored_store.take(),
                &command.frame,
                &verified.workflow,
                command.retry_checkpoint.is_some(),
            )?;
            let continuation = Continuation::take(&mut command, timer);
            let state = verified.restore(self, command, origin, store)?;
            Ok((continuation, state))
        }

        fn restore_and_resume_unowned_recovery(
            &mut self,
            command: RecoverRunCommand,
        ) -> RuntimeResult<()> {
            let next_seq = command.next_seq;
            let tenant = command.recovered_tenant;
            let issued = command.recovered_issued;
            let fencing_token = command.recovered_fencing_token;
            let (continuation, state) = self.restore_recovered_continuation(command)?;
            let attempt = state.run_attempt;
            self.admit_recovered_continuation(&continuation, state, tenant)?;
            self.publish_failed_ticket(continuation.boundary)?;
            if let Some(token) = fencing_token {
                self.fencing_tokens.restore(continuation.run, token);
            }
            // Both restore paths reserve the sequence slot via prepare_run_slots.
            // Publish only after admission so failures preserve any prior cursor.
            let _previous = self.journal_sequences.insert(continuation.run, next_seq);
            self.fencing_tokens.restore_issued(continuation.run, issued);
            self.publish_journal_attempt(continuation.run, attempt);
            continuation.resume(self)
        }

        fn admit_recovered_continuation(
            &mut self,
            continuation: &Continuation,
            state: RunState,
            tenant: Option<vb_core::ids::TenantId>,
        ) -> RuntimeResult<()> {
            if let Err(error) = continuation.gates.prepare(
                self,
                continuation.run,
                Some(&state),
                continuation.boundary,
            ) {
                self.release_frame(state.frame);
                return Err(error);
            }
            let initial = if continuation.gates.is_empty() {
                RuntimeState::Initial
            } else {
                RuntimeState::Resumable
            };
            self.admit_recovered_state(continuation.run, state, tenant, initial)
        }

        fn admit_recovered_state(
            &mut self,
            run: RunId,
            mut state: RunState,
            tenant: Option<vb_core::ids::TenantId>,
            initial: RuntimeState,
        ) -> RuntimeResult<()> {
            let rollback_frame = state.frame.clone();
            if let Err(error) = self.restore_recovered_quota(run, &mut state, tenant) {
                self.release_frame(state.frame);
                return Err(error);
            }
            self.terminal_runs_remove(run);
            if let Err(error) = self.admit_run_state(run, state, initial) {
                self.release_admission_quota(run)?;
                self.release_frame(rollback_frame);
                return Err(error);
            }
            Ok(())
        }
    }

    struct Continuation {
        run: RunId,
        boundary: RecoveredRunBoundary,
        timer: Option<PendingTimer>,
        gates: RecoveredGates,
    }

    impl Continuation {
        fn take(command: &mut RecoverRunCommand, timer: Option<PendingTimer>) -> Self {
            Self {
                run: command.run,
                boundary: command.boundary,
                timer,
                gates: RecoveredGates {
                    legacy: core::mem::take(&mut command.open_gates),
                    bound: core::mem::take(&mut command.bound_open_gates),
                },
            }
        }

        fn resume(self, shard: &mut Shard) -> RuntimeResult<()> {
            let suspended =
                match shard.restore_suspended_boundary(self.run, self.boundary, self.timer) {
                    Ok(suspended) => suspended,
                    Err(error) => {
                        shard.forget_refused_run(self.run)?;
                        return Err(error);
                    }
                };
            if !self.gates.is_empty() || suspended {
                self.gates.publish(shard);
                return Ok(());
            }
            shard.drive_recovered_run(self.run)
        }
    }
}
