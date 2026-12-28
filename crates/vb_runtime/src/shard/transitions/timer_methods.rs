impl Shard {
    pub(crate) fn await_timer(
        &mut self,
        run: RunId,
        state: RunState,
        kind: PendingTimerKind,
    ) -> RuntimeResult<TransitionOutcome> {
        let registration = self.prepare_await_timer_registration(run, state, kind)?;
        let AwaitTimerRegistration {
            state,
            step,
            register_timer,
            timer,
            ask_boundary_seq,
            deadline_event,
        } = registration;
        let mut state = state;
        if register_timer || kind == PendingTimerKind::Ask {
            let (updated, within_budget) =
                self.append_await_timer_schedule(run, state, step, kind, deadline_event)?;
            state = updated;
            if !within_budget {
                return Ok(TransitionOutcome::journal_budget_exceeded(state));
            }
        }
        self.finish_await_timer_registration(run, state, step, timer, ask_boundary_seq)
    }

    fn append_await_timer_schedule(
        &mut self,
        run: RunId,
        state: RunState,
        step: vb_core::ids::StepIdx,
        kind: PendingTimerKind,
        deadline_event: Option<RuntimeJournalEvent>,
    ) -> RuntimeResult<(RunState, bool)> {
        let schedule = match kind {
            PendingTimerKind::Wait => RuntimeJournalEvent::WaitScheduled { run, step },
            PendingTimerKind::Ask => RuntimeJournalEvent::AskScheduled { run, step },
        };
        let events: Vec<_> = deadline_event.into_iter().chain([schedule]).collect();
        let projected = self.journal_bytes_after_append(&state, &events);
        let (mut state, projected) = self.preserve_await_state(run, state, projected)?;
        if Self::journal_bytes_exceeds_budget(&state, projected) {
            return Ok((state, false));
        }
        if let Err(error) = self.append_journal_event_batch(&events) {
            self.run_state_insert(run, state)?;
            return Err(error);
        }
        state.journal_bytes_written = projected;
        Ok((state, true))
    }

    fn prepare_await_timer_registration(
        &mut self,
        run: RunId,
        state: RunState,
        kind: PendingTimerKind,
    ) -> RuntimeResult<AwaitTimerRegistration> {
        let step = state.frame.pc();
        let register_timer = crate::shard::helpers::timer_registration_required(&state, step);
        let deadline_event = register_timer
            .then(|| self.awaiting_deadline_event(run, &state, step))
            .flatten();
        let preceding = usize::from(deadline_event.is_some());
        let (state, generation) =
            self.prepare_await_timer_generation(run, state, register_timer, preceding)?;
        let ask_boundary_seq = self.prepare_ask_boundary_sequence(run, kind, preceding);
        let (state, ask_boundary_seq) = self.preserve_await_state(run, state, ask_boundary_seq)?;
        let timer = generation.map(|generation| {
            self.pending_timer_for_awaiting(&state, step, kind, generation)
        });
        let state = self.prepare_await_timer_storage(run, state, timer)?;
        Ok(AwaitTimerRegistration {
            state,
            step,
            register_timer,
            timer,
            ask_boundary_seq,
            deadline_event,
        })
    }

    fn preserve_await_state<T>(
        &mut self,
        run: RunId,
        state: RunState,
        result: RuntimeResult<T>,
    ) -> RuntimeResult<(RunState, T)> {
        match result {
            Ok(value) => Ok((state, value)),
            Err(primary) => {
                if let Err(rollback) = self.run_state_insert(run, state) {
                    return Err(RuntimeError::rollback_failed(
                        "await timer preflight",
                        primary,
                        rollback,
                    ));
                }
                Err(primary)
            }
        }
    }

    fn prepare_await_timer_storage(
        &mut self,
        run: RunId,
        state: RunState,
        timer: Option<PendingTimer>,
    ) -> RuntimeResult<RunState> {
        if let Some(timer) = timer
            && let Err(error) = self.prepare_pending_timer(run, timer)
        {
            self.run_state_insert(run, state)?;
            return Err(error);
        }
        Ok(state)
    }

    fn prepare_await_timer_generation(
        &mut self,
        run: RunId,
        state: RunState,
        register_timer: bool,
        preceding: usize,
    ) -> RuntimeResult<(RunState, Option<u64>)> {
        if !register_timer {
            return Ok((state, None));
        }
        match self.scheduled_timer_generation(run, preceding) {
            Ok(generation) => Ok((state, Some(generation))),
            Err(error) => {
                self.run_state_insert(run, state)?;
                Err(error)
            }
        }
    }

    fn prepare_ask_boundary_sequence(
        &mut self,
        run: RunId,
        kind: PendingTimerKind,
        preceding: usize,
    ) -> RuntimeResult<Option<vb_storage::EventSeq>> {
        if kind != PendingTimerKind::Ask {
            return Ok(None);
        }
        self.reserve_pending_ask_authority_slot(run)?;
        self.ask_boundary_sequence(run, preceding).map(Some)
    }

    fn finish_await_timer_registration(
        &mut self,
        run: RunId,
        state: RunState,
        step: vb_core::ids::StepIdx,
        timer: Option<PendingTimer>,
        ask_boundary_seq: Option<vb_storage::EventSeq>,
    ) -> RuntimeResult<TransitionOutcome> {
        self.add_executed_step_delta(run, state.frame.executed());
        if let Some(timer) = timer
            && let Err(error) = self.install_scheduled_timer(run, timer)
        {
            self.run_state_insert(run, state)?;
            return Err(error);
        }
        if let Some(boundary_seq) = ask_boundary_seq {
            self.record_pending_ask_authority(run, step, boundary_seq);
        }
        self.run_state_insert(run, state)?;
        Ok(TransitionOutcome::Applied)
    }
}
