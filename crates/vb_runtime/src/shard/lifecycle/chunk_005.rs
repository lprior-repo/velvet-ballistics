use crate::shard::transitions::TransitionOutcome;

impl Shard {
    fn prepare_awaiting_action(
        &self,
        run: RunId,
        mut state: RunState,
        ticket: ActionTicket,
        evidence: &mut EvidenceCollector,
    ) -> RuntimeResult<AwaitingActionPlan> {
        let (ticket, step) = self.prepare_scheduled_action_ticket(&mut state, ticket)?;
        let output = crate::shard::helpers::action_output_slot(&state, ticket.step)?;
        let input = crate::shard::helpers::action_input_slot(&state, ticket.step)?;
        let (mut journal_events, trace_events) =
            self.prepare_evidence_events(run, state.run_attempt.get(), evidence)?;
        self.append_retry_timer_resolution(run, &state, &mut journal_events)?;
        Self::push_drive_journal_event(
            &mut journal_events,
            RuntimeJournalEvent::ActionScheduledTicket {
                ticket,
                input,
                output,
                action_abi_digest: schedule_action_abi_digest(&state, ticket.action)?,
            },
        )?;
        Ok((journal_events, trace_events, state, ticket, step))
    }

    fn prepare_scheduled_action_ticket(
        &self,
        state: &mut RunState,
        ticket: ActionTicket,
    ) -> RuntimeResult<(ActionTicket, StepIdx)> {
        let step = state.frame.pc();
        let goes_on = self.fencing_tokens.goes_on(&ticket);
        let ticket = crate::shard::helpers::schedule_call(state, ticket, goes_on)?;
        Ok((ticket, step))
    }

    fn prepare_awaiting_timer(
        &self,
        run: RunId,
        state: RunState,
        kind: PendingTimerKind,
        evidence: &mut EvidenceCollector,
    ) -> RuntimeResult<AwaitingTimerPlan> {
        let step = state.frame.pc();
        let (mut journal_events, trace_events) =
            self.prepare_evidence_events(run, state.run_attempt.get(), evidence)?;
        let register_timer = crate::shard::helpers::timer_registration_required(&state, step);
        let (timer, ask_boundary_seq) = self.prepare_awaiting_schedule(
            run,
            &state,
            step,
            kind,
            register_timer,
            &mut journal_events,
        )?;
        Ok((journal_events, trace_events, state, timer, ask_boundary_seq))
    }

    fn prepare_awaiting_schedule(
        &self,
        run: RunId,
        state: &RunState,
        step: StepIdx,
        kind: PendingTimerKind,
        register_timer: bool,
        journal_events: &mut Vec<RuntimeJournalEvent>,
    ) -> RuntimeResult<(Option<PendingTimer>, Option<vb_storage::EventSeq>)> {
        let ask = kind == PendingTimerKind::Ask;
        if !register_timer && !ask {
            return Ok((None, None));
        }
        let decision = crate::shard::awaiting_kernel::prepare_awaiting_schedule(
            register_timer,
            ask,
        );
        if decision.deadline && let Some(deadline) = self.awaiting_deadline_event(run, state, step) {
            Self::push_drive_journal_event(journal_events, deadline)?;
        }
        self.finish_awaiting_schedule(run, state, step, kind, decision, journal_events)
    }

    // Both sequence numbers use the journal length after any deadline, before the schedule.
    fn finish_awaiting_schedule(
        &self,
        run: RunId,
        state: &RunState,
        step: StepIdx,
        kind: PendingTimerKind,
        decision: crate::shard::awaiting_kernel::AwaitingScheduleDecision,
        journal_events: &mut Vec<RuntimeJournalEvent>,
    ) -> RuntimeResult<(Option<PendingTimer>, Option<vb_storage::EventSeq>)> {
        let boundary_seq = if decision.boundary {
            Some(self.ask_boundary_sequence(run, journal_events.len())?)
        } else {
            None
        };
        let timer = if decision.timer {
            let generation = self.scheduled_timer_generation(run, journal_events.len())?;
            Some(self.pending_timer_for_awaiting(state, step, kind, generation))
        } else {
            None
        };
        Self::push_drive_journal_event(journal_events, awaiting_schedule_event(run, step, kind))?;
        Ok((timer, boundary_seq))
    }

    fn apply_awaiting_action(
        &mut self,
        run: RunId,
        state: RunState,
        ticket: ActionTicket,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        self.commit_awaiting_action(run, state, ticket, evidence)
    }

    fn apply_awaiting_timer(
        &mut self,
        run: RunId,
        state: RunState,
        kind: PendingTimerKind,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        self.commit_awaiting_timer(run, state, kind, evidence)
    }

    fn apply_terminal_finished(
        &mut self,
        run: RunId,
        state: RunState,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        if evidence.is_empty() {
            return self.apply_empty_terminal(run, state, true);
        }
        let result =
            crate::shard::helpers::result_slot_for_finished_run(&state).unwrap_or(SlotIdx::ZERO);
        let terminal_event = RuntimeJournalEvent::RunFinished {
            run,
            result,
            attempt: state.run_attempt.get(),
        };
        self.commit_finished_run(run, state, evidence, terminal_event)
    }

    fn apply_terminal_failed(
        &mut self,
        run: RunId,
        state: RunState,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        if evidence.is_empty() {
            return self.apply_empty_terminal(run, state, false);
        }
        let (journal_events, trace_events) = self
            .prepare_evidence_events(run, state.run_attempt.get(), evidence)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        self.commit_failed_run(run, state, &journal_events, trace_events)
    }

    fn apply_empty_terminal(
        &mut self,
        run: RunId,
        state: RunState,
        finished: bool,
    ) -> Result<(), DriveApplyFailure> {
        self.reserve_terminal_run_slot(run)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        let outcome = if finished {
            self.finish_run(run, state)
        } else {
            self.fail_run_state(run, state)
        }
        .map_err(DriveApplyFailure::AfterCommit)?;
        if let TransitionOutcome::JournalBudgetExceeded(state) = outcome {
            return self.fail_run_on_journal_budget(run, *state, Vec::new());
        }
        let event = if finished {
            RuntimeEvent::DriveFinished
        } else {
            RuntimeEvent::Fail
        };
        self.apply(run, event)
            .map_err(DriveApplyFailure::AfterCommit)
    }

    /// Journals the drive's evidence, RunFailed and the retry checkpoint as one
    /// batch. On `BeforeCommit` the caller restores its copy of the run.
    fn commit_failed_run(
        &mut self,
        run: RunId,
        state: RunState,
        evidence: &[RuntimeJournalEvent],
        trace_events: Vec<TraceEvent>,
    ) -> Result<(), DriveApplyFailure> {
        self.reserve_terminal_run_slot(run)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        let failed = self
            .commit_run_failure(
                run,
                evidence,
                state.frame.pc(),
                &state,
                crate::shard::run_failure::BudgetGate::Enforced,
            )
            .map_err(DriveApplyFailure::BeforeCommit)?;
        let Some(failed) = failed else {
            return self.fail_run_on_journal_budget(run, state, trace_events);
        };
        self.publish_failed_run(run, failed, trace_events)
    }

    fn commit_finished_run(
        &mut self,
        run: RunId,
        mut state: RunState,
        evidence: &mut EvidenceCollector,
        terminal_event: RuntimeJournalEvent,
    ) -> Result<(), DriveApplyFailure> {
        let (mut journal_events, trace_events) = self
            .prepare_evidence_events(run, state.run_attempt.get(), evidence)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        Self::push_drive_journal_event(&mut journal_events, terminal_event)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        if !self
            .charge_drive_journal_bytes(&mut state, &journal_events)
            .map_err(DriveApplyFailure::BeforeCommit)?
        {
            return self.fail_run_on_journal_budget(run, state, trace_events);
        }
        self.commit_finished_events(run, state, &journal_events, trace_events)
    }

    fn commit_finished_events(
        &mut self,
        run: RunId,
        state: RunState,
        journal_events: &[RuntimeJournalEvent],
        trace_events: Vec<TraceEvent>,
    ) -> Result<(), DriveApplyFailure> {
        self.reserve_terminal_run_slot(run)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        self.append_journal_event_batch(journal_events)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        self.push_trace_events(trace_events);
        self.finish_run_after_journaled(run, state)
            .map_err(DriveApplyFailure::AfterCommit)?;
        self.apply(run, RuntimeEvent::DriveFinished)
            .map_err(DriveApplyFailure::AfterCommit)
    }
}

include!("chunk_005_helpers.rs");
