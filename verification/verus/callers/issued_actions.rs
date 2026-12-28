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

    fn issued_with(&self, ticket: &ActionTicket) -> Issued {
        issued::after(
            self.issued.get(&ticket.run).copied().unwrap_or_default(),
            call(ticket),
        )
    }
}

fn issued_in(events: &[vb_storage::JournalEvent]) -> Issued {
    events
        .iter()
        .fold(Issued::default(), |so_far, event| match event {
            vb_storage::JournalEvent::ActionScheduledTicket { ticket, .. } => {
                issued::after(so_far, call(ticket))
            }
            _ => so_far,
        })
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
