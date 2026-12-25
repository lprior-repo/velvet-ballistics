impl Shard {
    pub fn handle_resume(&mut self, run: RunId) -> Result<ResumeResult, ResumeError> {
        self.validate_run_exists(run)?;
        if let Some(gate) = self.open_gate_for(run) {
            return Err(ResumeError::GateOpen { run_id: run, gate });
        }
        let current_state = self.get_runtime_state_or_running(run);
        let decision = crate::shard::resume_decision::resume_decision(
            current_state == RuntimeState::Running,
            current_state == RuntimeState::Resumable,
            self.pending_retry_timer(run),
            self.has_live_suspension(run),
        );
        match decision {
            crate::shard::resume_decision::ResumeDecision::AlreadyRunning => {
                Ok(self.resume_receipt(run, ResumeStatus::AlreadyRunning))
            }
            crate::shard::resume_decision::ResumeDecision::AlreadySuspended => {
                self.gate_compat_for_resume(run)
                    .map_err(ResumeError::journal_append_failed_with_source)?;
                Ok(self.resume_receipt(run, ResumeStatus::AlreadySuspended))
            }
            crate::shard::resume_decision::ResumeDecision::NotResumable => {
                Err(ResumeError::NotResumable {
                    run_id: run,
                    current_state,
                })
            }
            crate::shard::resume_decision::ResumeDecision::Drive => self.resume_and_drive(run),
        }
    }

    fn resume_and_drive(&mut self, run: RunId) -> Result<ResumeResult, ResumeError> {
        let timestamp = self.append_resumed_event(run)?;
        let drive_result = self.drive_run(run);
        self.observe_resume_drive_result(run, drive_result)?;
        Ok(ResumeResult {
            run_id: run,
            status: ResumeStatus::Resumed,
            timestamp,
        })
    }

    fn resume_receipt(&self, run: RunId, status: ResumeStatus) -> ResumeResult {
        ResumeResult {
            run_id: run,
            status,
            timestamp: current_timestamp(),
        }
    }
}
