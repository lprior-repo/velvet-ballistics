use crate::shard::helpers::ask_reply::{self, Judged, Reply, Room};

enum DriveApplyFailure {
    BeforeCommit(RuntimeError),
    AfterCommit(RuntimeError),
    /// The batch starts with the failure of an action, and the journal budget cannot hold it.
    FailureWithoutRoom,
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
    pub(crate) fn handle_ask_answer(&mut self, answer: AskAnswer) -> RuntimeResult<()> {
        let run = answer.ticket.run;
        self.validate_ask_answer_request(answer)?;
        self.validate_pending_ask_answer(answer)?;
        self.commit_ask_answer(run, answer)
    }

    pub(crate) fn handle_ipc_ask_answer(&mut self, answer: AskAnswer) -> RuntimeResult<()> {
        if !self.owns_pending_ask_answer(answer) {
            let reason = String::from("the question is no longer open");
            self.trace_ring
                .record_dropped_command(answer.ticket.run, reason);
            return Ok(());
        }
        let run = answer.ticket.run;
        self.validate_ask_answer_request(answer)?;
        self.commit_ask_answer(run, answer)
    }

    fn commit_ask_answer(&mut self, run: RunId, answer: AskAnswer) -> RuntimeResult<()> {
        if self.append_ask_answer_events(run, answer)? {
            return self.fail_command_run_on_journal_budget(run);
        }
        self.apply_ask_answer_to_run(run, answer)
    }

    pub(crate) fn validate_ask_answer_request(&self, answer: AskAnswer) -> RuntimeResult<()> {
        let state = self
            .run_state_get(answer.ticket.run())
            .ok_or(RuntimeError::RunNotFound)?;
        let room = Self::ask_reply_room(state);
        let reply = Reply {
            secret: answer.taint == Taint::Secret,
            bytes: answer.encoded_len,
            slot: answer.answer_slot.as_usize(),
            resume: answer.ticket.resume_step.as_usize(),
        };
        match ask_reply::judge(reply, room) {
            Judged::Fits => state
                .store
                .validate_slot_value_taint(answer.value, answer.taint)
                .map_err(|_| RuntimeError::InvalidActionCompletion),
            Judged::Secret => Err(RuntimeError::SecretResultNotAllowed),
            Judged::TooLong => Err(RuntimeError::IpcPayloadSizeExceeded {
                size: reply.bytes,
                max: room.bytes,
            }),
            Judged::OutOfPlace => Err(RuntimeError::RunNotFound),
        }
    }

    fn ask_reply_room(state: &RunState) -> Room {
        let contract = state.workflow.resource_contract();
        Room {
            secrets: contract.allows_secret_results.allows(),
            bytes: contract.max_ipc_payload_bytes,
            slots: usize::from(state.frame.slot_count()),
            steps: usize::from(state.frame.step_count()),
        }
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
