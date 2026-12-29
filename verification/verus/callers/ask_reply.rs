const CALLS: [&str; 2] = ["ask_reply::judge", "ask_reply::speaks_for"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_002.rs"]
mod chunk_002 {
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
}
}

#[path = "crates/vb_runtime/src/shard/ask_authority.rs"]
mod ask_authority {
impl Shard {
    pub(crate) fn lookup_pending_ask_ticket_for_slot(
        &self,
        run: RunId,
        slot: SlotIdx,
    ) -> Option<AskTicket> {
        self.current_pending_ask_ticket(run)
            .filter(|open| ask_reply::speaks_for(true, slot.get(), open.answer_slot().get()))
    }

    pub(crate) fn validate_pending_ask_answer(&self, answer: AskAnswer) -> RuntimeResult<()> {
        if !self.owns_pending_ask_answer(answer) {
            return Err(RuntimeError::InvalidActionCompletion);
        }
        Ok(())
    }

    pub(crate) fn owns_pending_ask_answer(&self, answer: AskAnswer) -> bool {
        let open = self.pending_ask_ticket(answer.ticket.run(), answer.ticket.ask_step());
        ask_reply::speaks_for(
            open == Some(answer.ticket),
            answer.answer_slot.get(),
            answer.ticket.answer_slot().get(),
        )
    }
}
}
