const CALLS: [&str; 1] = ["issued::after"];

#[path = "crates/vb_runtime/src/shard/fencing.rs"]
mod fencing {
impl FencingTokens {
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
