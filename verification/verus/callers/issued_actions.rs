const CALLS: [&str; 2] = ["issued::after", "issued::goes_on"];

#[path = "crates/vb_runtime/src/shard/fencing.rs"]
mod fencing {
impl FencingTokens {
    pub(crate) fn goes_on(&self, ticket: &ActionTicket) -> bool {
        issued::goes_on(
            self.issued.get(&ticket.run).copied().unwrap_or_default(),
            call(ticket),
        )
    }

    pub(crate) fn issued_with(&self, ticket: &ActionTicket) -> Issued {
        issued::after(
            self.issued.get(&ticket.run).copied().unwrap_or_default(),
            call(ticket),
        )
    }

}

const fn call(ticket: &ActionTicket) -> Call {
    Call {
        run_attempt: ticket.run_attempt,
        step: ticket.step.get(),
        seq: ticket.seq.get(),
        attempt: ticket.attempt,
    }
}

pub(crate) const fn issued_behind(before: Issued, ticket: &ActionTicket) -> Issued {
    issued::after(before, call(ticket))
}

}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005.rs"]
mod chunk_005 {
impl Shard {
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
}
}
