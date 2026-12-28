const CALLS: [&str; 1] = ["issued::after"];

#[path = "crates/vb_runtime/src/shard/fencing.rs"]
mod fencing {
impl FencingTokens {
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

