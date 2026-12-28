use vb_core::ids::{RunId, SlotIdx, StepIdx};

use super::boundary_kernel;
use super::helpers::ask_reply;
use super::helpers::timer::{pause_at, timer_use};
use super::types::{AskAnswer, AskTicket, PendingAskAuthority, RunState, Shard};
use crate::{RuntimeError, RuntimeResult};

impl Shard {
    #[must_use]
    pub fn lookup_pending_ask_ticket(&self, run: RunId, ask_step: StepIdx) -> Option<AskTicket> {
        self.pending_ask_ticket(run, ask_step)
    }

    #[must_use]
    pub(crate) fn lookup_pending_ask_ticket_for_slot(
        &self,
        run: RunId,
        slot: SlotIdx,
    ) -> Option<AskTicket> {
        self.current_pending_ask_ticket(run)
            .filter(|open| ask_reply::speaks_for(true, slot.get(), open.answer_slot().get()))
    }

    pub(crate) fn current_pending_ask_ticket(&self, run: RunId) -> Option<AskTicket> {
        let ask_step = self.pending_ask_authorities.get(&run)?.step;
        self.pending_ask_ticket(run, ask_step)
    }

    pub(crate) fn pending_ask_ticket(&self, run: RunId, ask_step: StepIdx) -> Option<AskTicket> {
        let state = self.run_state_get(run)?;
        let authority = *self.pending_ask_authorities.get(&run)?;
        if !Self::is_asking_boundary_current(state, authority, ask_step) {
            return None;
        }
        let (resume_step, answer_slot, timeout_slot) = state.workflow.ask_resume(ask_step)?;
        if !self.ask_timer_matches(run, ask_step, timeout_slot) {
            return None;
        }
        Some(AskTicket::issued(
            run,
            ask_step,
            resume_step,
            answer_slot,
            authority.boundary_seq,
        ))
    }

    fn is_asking_boundary_current(
        state: &RunState,
        authority: PendingAskAuthority,
        ask_step: StepIdx,
    ) -> bool {
        boundary_kernel::ask_is_open(
            authority.step.get(),
            state.frame.pc().get(),
            ask_step.get(),
            pause_at(state, ask_step),
        )
    }

    fn ask_timer_matches(
        &self,
        run: RunId,
        ask_step: StepIdx,
        timeout: Option<vb_core::ids::SlotIdx>,
    ) -> bool {
        let armed = self
            .pending_timer_get(run)
            .map(|timer| (timer.step.get(), timer_use(timer.kind)));
        boundary_kernel::ask_timer_fits(timeout.is_some(), armed, ask_step.get())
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

    pub(crate) fn record_pending_ask_authority(
        &mut self,
        run: RunId,
        step: StepIdx,
        boundary_seq: vb_storage::EventSeq,
    ) {
        let _previous = self
            .pending_ask_authorities
            .insert(run, PendingAskAuthority { step, boundary_seq });
    }

    pub(crate) fn clear_pending_ask_authority(&mut self, run: RunId) {
        let _removed = self.pending_ask_authorities.swap_remove(&run);
    }
}
