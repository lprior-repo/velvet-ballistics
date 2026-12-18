impl Shard {
    fn reserve_cancel_kill_terminalization(&mut self, run: RunId) -> RuntimeResult<()> {
        self.reserve_checked_out_run_slot(run)?;
        self.reserve_terminal_run_slot(run)
    }

    fn append_cancel_terminal_events(
        &mut self,
        run: RunId,
        reason: Option<String>,
        attempt: u16,
    ) -> RuntimeResult<()> {
        self.append_terminal_events_with_pending_action(
            run,
            RuntimeJournalEvent::RunCancelled {
                run,
                reason,
                attempt,
            },
        )
    }

    fn append_kill_terminal_events(&mut self, run: RunId, attempt: u16) -> RuntimeResult<()> {
        self.append_terminal_events_with_pending_action(
            run,
            RuntimeJournalEvent::RunKilled { run, attempt },
        )
    }

    fn append_terminal_events_with_pending_action(
        &mut self,
        run: RunId,
        terminal: RuntimeJournalEvent,
    ) -> RuntimeResult<()> {
        let pending = self.pending_action_get(run).map(|ticket| {
            let abandoned = RuntimeJournalEvent::ActionAbandoned { ticket };
            (ticket.run == run, abandoned)
        });
        match terminal::batch(pending, terminal) {
            terminal::Batch::Foreign => Err(RuntimeError::InvalidActionCompletion),
            terminal::Batch::Single(event) => self.record_command_journal_events(run, [event]),
            terminal::Batch::Pair(first, last) => {
                self.record_command_journal_events(run, [first, last])
            }
        }
    }

    pub(crate) fn require_pending_action_ownership(
        &self,
        ticket: ActionTicket,
    ) -> RuntimeResult<()> {
        if !self.run_state_contains(ticket.run) {
            return Err(RuntimeError::RunNotFound);
        }
        self.require_closed_action_gates(ticket.run)?;
        match self.pending_action_get(ticket.run) {
            Some(pending) if pending.same_invocation(&ticket) => {
                self.require_current_fencing_token(ticket)
            }
            Some(pending) if self.stale_run_attempt(ticket, pending) => {
                Err(RuntimeError::StaleAttempt {
                    incoming: ticket.run_attempt,
                    current: pending.run_attempt,
                })
            }
            Some(pending) if self.stale_action_attempt(ticket, pending) => {
                Err(RuntimeError::StaleAttempt {
                    incoming: ticket.attempt,
                    current: pending.attempt,
                })
            }
            Some(_) | None => Err(RuntimeError::InvalidActionCompletion),
        }
    }

    fn stale_run_attempt(&self, ticket: ActionTicket, pending: ActionTicket) -> bool {
        ticket.run_attempt > 0
            && ticket.run_attempt < pending.run_attempt
            && self
                .run_state_get(ticket.run)
                .is_some_and(|state| state.run_attempt.get() == pending.run_attempt)
            && ticket.run == pending.run
            && ticket.step == pending.step
            && ticket.seq == pending.seq
            && ticket.action == pending.action
            && ticket.attempt > 0
            && ticket.capacity > 0
            && ticket.attempt <= ticket.capacity
            && ticket.attempt == pending.attempt
            && ticket.capacity == pending.capacity
            && vb_core::action::action_ticket_has_valid_key(ticket)
    }

    fn stale_action_attempt(&self, ticket: ActionTicket, pending: ActionTicket) -> bool {
        ticket.attempt > 0
            && ticket.attempt < pending.attempt
            && ticket.run == pending.run
            && ticket.step == pending.step
            && ticket.action == pending.action
            && ticket.capacity == pending.capacity
            && vb_core::action::action_ticket_has_valid_key(ticket)
            && ticket.seq <= pending.seq
    }

    fn require_closed_action_gates(&self, run: RunId) -> RuntimeResult<()> {
        if let Some(gate) = self.open_gate_for(run) {
            return Err(RuntimeError::GateOpenBlocksResume { run, gate });
        }
        Ok(())
    }

    fn require_current_fencing_token(&self, ticket: ActionTicket) -> RuntimeResult<()> {
        if self
            .fencing_tokens
            .accepts(ticket.run, ticket.fencing_token)
        {
            Ok(())
        } else {
            Err(RuntimeError::StaleFencingToken {
                incoming: ticket.fencing_token,
            })
        }
    }

    pub(crate) fn reject_legacy_action_completion(&self, run: RunId) -> RuntimeResult<()> {
        if !self.run_state_contains(run) {
            return Err(RuntimeError::RunNotFound);
        }
        self.require_closed_action_gates(run)?;
        Err(RuntimeError::InvalidActionCompletion)
    }
}
