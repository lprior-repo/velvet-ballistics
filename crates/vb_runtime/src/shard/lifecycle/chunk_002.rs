enum DriveApplyFailure {
    BeforeCommit(RuntimeError),
    AfterCommit(RuntimeError),
}

type DriveJournalEvents = Vec<RuntimeJournalEvent>;
type DriveTraceEvents = Vec<TraceEvent>;
type AwaitingActionPlan = (
    DriveJournalEvents,
    DriveTraceEvents,
    RunState,
    ActionTicket,
    StepIdx,
);
type AwaitingTimerPlan = (
    DriveJournalEvents,
    DriveTraceEvents,
    RunState,
    Option<PendingTimer>,
    Option<vb_storage::EventSeq>,
);

impl Shard {
    /// Handles an ask answer for a suspended run.
    ///
    /// # Flux refinement (PO-vb282my-AA-FLUX-001):
    /// Atomic journal-before-mutation ordering guarantee:
    /// SlotWritten, AskAnswered, and StepSucceeded are appended as one
    /// same-run journal batch. The shard advances the per-run sequence only
    /// after the batch returns Ok, so a failed answer append cannot leave a
    /// partial durable prefix or mutate the live run frame / pending timer.
    ///
    /// Flux signature (requires flux-rs toolchain):
    /// ```flux
    /// #[flux_rs::sig(fn(&mut Shard, answer: AskAnswer) -> RuntimeResult<()>
    ///     ensures result.is_err() || journal_has(SlotWritten{run, slot})
    /// )]
    /// ```
    pub(crate) fn handle_ask_answer(&mut self, answer: AskAnswer) -> RuntimeResult<()> {
        let run = answer.ticket.run;
        self.validate_ask_answer_request(run, answer)?;
        if self.append_ask_answer_events(run, answer)? {
            return self.fail_command_run_on_journal_budget(run);
        }
        self.apply_ask_answer_to_run(run, answer)
    }

    fn validate_ask_answer_request(&self, run: RunId, answer: AskAnswer) -> RuntimeResult<()> {
        if !self.run_state_contains(run) {
            return Err(RuntimeError::RunNotFound);
        }
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        let contract = state.workflow.resource_contract();
        if answer.taint == Taint::Secret && !contract.allows_secret_results.allows() {
            return Err(RuntimeError::SecretResultNotAllowed);
        }
        if answer.encoded_len > contract.max_ipc_payload_bytes {
            return Err(RuntimeError::IpcPayloadSizeExceeded {
                size: answer.encoded_len,
                max: contract.max_ipc_payload_bytes,
            });
        }
        if answer.answer_slot.as_usize() >= usize::from(state.frame.slot_count())
            || answer.ticket.resume_step.as_usize() >= usize::from(state.frame.step_count())
        {
            return Err(RuntimeError::RunNotFound);
        }
        self.validate_pending_ask_answer(answer)?;
        Ok(())
    }

    fn append_ask_answer_events(&mut self, run: RunId, answer: AskAnswer) -> RuntimeResult<bool> {
        let encoded_answer_value =
            postcard::to_allocvec(&answer.value).map_err(|_| RuntimeError::EncodeFailed)?;
        self.append_command_journal_events(
            run,
            Self::ask_answer_journal_events(run, answer, encoded_answer_value),
        )
    }

    fn ask_answer_journal_events(
        run: RunId,
        answer: AskAnswer,
        encoded_answer_value: Vec<u8>,
    ) -> [RuntimeJournalEvent; 3] {
        [
            RuntimeJournalEvent::SlotWritten {
                run,
                slot: answer.answer_slot,
                value: encoded_answer_value,
                taint: answer.taint,
                extra: None,
            },
            RuntimeJournalEvent::AskAnswered {
                run,
                step: answer.ticket.ask_step,
                slot: answer.answer_slot,
            },
            RuntimeJournalEvent::StepSucceeded {
                run,
                step: answer.ticket.ask_step,
                output: answer.answer_slot,
                attempt: 1,
            },
        ]
    }

    fn apply_ask_answer_to_run(&mut self, run: RunId, answer: AskAnswer) -> RuntimeResult<()> {
        let state = self
            .run_state_get_mut(run)
            .ok_or(RuntimeError::RunNotFound)?;
        state
            .frame
            .write_slot_with_taint(answer.answer_slot, answer.value, answer.taint)
            .map_err(|_| RuntimeError::RunNotFound)?;
        state.frame.mark_running(answer.ticket.ask_step)?;
        state.frame.mark_succeeded(answer.ticket.ask_step)?;
        state
            .frame
            .set_pc(answer.ticket.resume_step)
            .map_err(|_| RuntimeError::RunNotFound)?;
        self.clear_pending_ask_authority(run);
        let _removed_timer = self.pending_timer_remove(run);
        self.trace_ring.push(TraceEvent::AskAnswered {
            run,
            step: answer.ticket.ask_step,
            slot: answer.answer_slot,
        });
        self.drive_run(run)
    }
}
