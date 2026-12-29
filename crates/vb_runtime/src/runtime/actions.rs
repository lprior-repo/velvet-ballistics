impl Runtime {
    pub fn complete_action(&self, run: RunId, _step: StepIdx) -> RuntimeResult<()> {
        self.shard_for_run(run)?
            .reject_legacy_action_completion(run)
    }

    pub fn complete_action_with_output(
        &mut self,
        ticket: ActionTicket,
        output: ActionOutputReady,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for_mut(ticket.run)?;
        shard.require_pending_action_ownership(ticket)?;
        shard.reject_unregistered_completion(ticket)?;
        if let Some(state) = shard.run_state_get(ticket.run) {
            crate::shard::lifecycle::preflight_action_completion(state, ticket, output)?;
        }
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output })
    }
    pub fn validate_slot_value(
        &self,
        run: RunId,
        value: vb_core::SlotValue,
        taint: vb_core::Taint,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for_run(run)?;
        let state = shard.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        state.store.validate_slot_value_taint(value, taint)?;
        Ok(())
    }

    pub fn complete_action_from_ipc(
        &mut self,
        ticket: ActionTicket,
        output: ActionOutputReady,
    ) -> RuntimeResult<()> {
        let correlation = self.queries.ticket;
        let shard = self.shard_for_mut(ticket.run)?;
        shard.require_pending_action_ownership(ticket)?;
        shard.reject_unregistered_completion(ticket)?;
        if let Some(state) = shard.run_state_get(ticket.run) {
            crate::shard::lifecycle::preflight_action_completion(state, ticket, output)?;
        }
        shard.enqueue_ticketed(
            ShardCommand::IpcActionCompleted { ticket, output },
            correlation,
        )
    }

    pub fn fail_action(&self, ticket: ActionTicket, failure: ActionFailure) -> RuntimeResult<()> {
        let shard = self.shard_for(ticket.run)?;
        shard.require_pending_action_ownership(ticket)?;
        shard.enqueue(ShardCommand::RuntimeActionFailed { ticket, failure })
    }

    pub fn fail_action_from_ipc(
        &self,
        ticket: ActionTicket,
        failure: ActionFailure,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for(ticket.run)?;
        shard.require_pending_action_ownership(ticket)?;
        shard.preflight_ipc_failure(ticket, &failure)?;
        shard.enqueue_ticketed(
            ShardCommand::IpcActionFailed { ticket, failure },
            self.queries.ticket,
        )
    }

    #[must_use]
    pub fn is_pending_action_ticket(&self, ticket: ActionTicket) -> bool {
        self.shard_for_run(ticket.run)
            .ok()
            .and_then(|shard| shard.pending_action_get(ticket.run))
            == Some(ticket)
    }

    #[must_use]
    pub fn lookup_pending_action_ticket(&self, run: RunId, step: u64) -> Option<ActionTicket> {
        let step = u16::try_from(step).ok()?;
        self.shard_for_run(run)
            .ok()?
            .pending_action_get(run)
            .filter(|ticket| ticket.step.get() == step)
    }

    #[must_use]
    pub fn lookup_pending_ask_ticket(
        &self,
        run: RunId,
        ask_step: vb_core::ids::StepIdx,
    ) -> Option<crate::shard::AskTicket> {
        self.shard_for_run(run)
            .ok()?
            .pending_ask_ticket(run, ask_step)
    }

    #[must_use]
    pub fn lookup_pending_ask_ticket_for_slot(
        &self,
        run: RunId,
        slot: vb_core::ids::SlotIdx,
    ) -> Option<crate::shard::AskTicket> {
        self.shard_for_run(run)
            .ok()?
            .lookup_pending_ask_ticket_for_slot(run, slot)
    }

    #[must_use]
    pub fn current_pending_ask_ticket(&self, run: RunId) -> Option<crate::shard::AskTicket> {
        self.shard_for_run(run)
            .ok()?
            .current_pending_ask_ticket(run)
    }

    /// Why a run that failed here cannot be retried. `None` when its retry
    /// checkpoint is in the journal or this runtime did not fail the run.
    #[must_use]
    pub fn retry_withheld(&self, run: RunId) -> Option<crate::shard::RetryWithheld> {
        self.shard_for_run(run).ok()?.retry_withheld(run)
    }

    pub fn list_events(&self, run: RunId) -> RuntimeResult<Vec<TraceEvent>> {
        let shard = self.shard_for_run(run)?;
        let limit = shard.trace_ring().capacity();
        Ok(shard.trace_ring().snapshot_for_run(run, limit))
    }

    pub fn answer_ask(&self, answer: AskAnswer) -> RuntimeResult<()> {
        let run = answer.ticket.run();
        let shard = self.shard_for_run(run)?;
        shard.validate_pending_ask_answer(answer)?;
        self.validate_slot_value(run, answer.value, answer.taint)
            .map_err(|_| RuntimeError::InvalidActionCompletion)?;
        shard.enqueue(ShardCommand::AskAnswered { answer })
    }

    pub fn answer_ask_from_ipc(&self, answer: AskAnswer) -> RuntimeResult<()> {
        let run = answer.ticket.run();
        let shard = self.shard_for_run(run)?;
        shard.validate_pending_ask_answer(answer)?;
        shard.validate_ask_answer_request(answer)?;
        shard.enqueue_ticketed(ShardCommand::IpcAskAnswered { answer }, self.queries.ticket)
    }

    pub fn open_bound_gate(
        &self,
        run: RunId,
        gate: vb_core::manual_gate::BoundManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
    ) -> RuntimeResult<()> {
        if gate.gate.run != run {
            return Err(RuntimeError::GateRunMismatch {
                gate: gate.gate.id,
                expected: run,
                actual: gate.gate.run,
            });
        }
        let shard = self.shard_for_run(run)?;
        shard.enqueue(ShardCommand::OpenBoundGate {
            gate,
            opened_at_ms,
            requester,
        })
    }

    pub fn escalate_bound_gate(
        &self,
        run: RunId,
        gate: vb_core::manual_gate::GateId,
        now_ms: u64,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for_run(run)?;
        shard.enqueue(ShardCommand::EscalateBoundGate { run, gate, now_ms })
    }

    pub fn submit_gate_decision(&self, run: RunId, input: GateDecisionInput) -> RuntimeResult<()> {
        let shard = self.shard_for_run(run)?;
        shard.validate_open_gate_decision(run, &input)?;
        shard.enqueue(ShardCommand::SubmitGateDecision { run, input })
    }

    pub fn submit_bound_gate_decision(
        &self,
        run: RunId,
        input: GateDecisionInput,
    ) -> RuntimeResult<()> {
        self.submit_bound_gate_decision_with_trust(
            run,
            input,
            vb_core::manual_gate::OperatorTrust::InProcessCaller,
        )
    }

    pub fn submit_bound_gate_decision_from_local_socket(
        &self,
        run: RunId,
        input: GateDecisionInput,
    ) -> RuntimeResult<()> {
        self.submit_bound_gate_decision_with_trust(
            run,
            input,
            vb_core::manual_gate::OperatorTrust::LocalSocketClaim,
        )
    }

    fn submit_bound_gate_decision_with_trust(
        &self,
        run: RunId,
        input: GateDecisionInput,
        operator_trust: vb_core::manual_gate::OperatorTrust,
    ) -> RuntimeResult<()> {
        let shard = self.shard_for_run(run)?;
        shard.validate_open_bound_gate_decision(run, &input)?;
        shard.check_bound_gate_decision_fits(run, &input, operator_trust)?;
        shard.enqueue_ticketed(
            ShardCommand::SubmitBoundGateDecision {
                run,
                input,
                operator_trust,
            },
            self.queries.ticket,
        )
    }

    pub fn timer_fired(&self, run: RunId) -> RuntimeResult<()> {
        let _shard = self.shard_for_run(run)?;
        Err(RuntimeError::InvalidTimerFire)
    }

    pub fn capture_timer_entry(&self, run: RunId) -> RuntimeResult<TimerEntry> {
        let shard = self.shard_for_run(run)?;
        shard.timer_entry(run).ok_or(RuntimeError::InvalidTimerFire)
    }

    pub fn timer_entry_fired(&self, entry: TimerEntry) -> RuntimeResult<()> {
        let shard = self.shard_for_run(entry.run)?;
        if shard.timer_entry(entry.run) != Some(entry) {
            return Err(RuntimeError::InvalidTimerFire);
        }
        shard.enqueue(ShardCommand::TimerFired {
            run: entry.run,
            generation: entry.generation,
            deadline: entry.deadline,
            kind: entry.kind,
        })
    }

    pub fn take_inspect_response(&mut self, run: RunId) -> RuntimeResult<Option<InspectResponse>> {
        let shard = self.shard_for_run_mut(run)?;
        Ok(shard.take_inspect_response())
    }

    pub fn drain_trace(&mut self) -> Vec<TraceEvent> {
        let mut events = Vec::new();
        for shard in &mut self.shards {
            let capacity = shard.trace_ring_mut().capacity();
            shard.trace_ring_mut().drain_into(capacity, &mut events);
        }
        events
    }

    pub fn drain_trace_for_run(&mut self, run: RunId, max_records: usize) -> Vec<TraceEvent> {
        self.shards
            .iter_mut()
            .fold(Vec::new(), |mut events, shard| {
                let remaining = max_records.saturating_sub(events.len());
                events.extend(shard.trace_ring_mut().drain_for_run(run, remaining));
                events
            })
    }
}
