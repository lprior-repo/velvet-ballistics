const CALLS: [&str; 1] = ["held_kernel::after"];

#[path = "crates/vb_runtime/src/recovery/full/pending/rows.rs"]
mod rows {
impl PendingTickets {
    pub(crate) fn push(
        &mut self,
        row: &E,
        run: RunId,
        workflow: &CompiledWorkflow,
        expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
    ) {
        let Some(key) = action_of(row) else {
            return;
        };
        let (step, action) = key;
        let of = RecoveredPendingAction { step, action };
        let effect =
            pending_action_event_effect(run, &of, row, workflow, expected_action_abi_digests);
        let before = self.0.get(&key);
        if let Some(row) = reading(before, &effect) {
            let now = held_kernel::after(held(before), row);
            self.settle(key, now, effect);
        }
    }

    fn settle(
        &mut self,
        key: (StepIdx, ActionId),
        now: Held,
        effect: RuntimeResult<PendingActionEventEffect>,
    ) {
        match (now, effect) {
            (Held::Nothing, _) => {
                self.0.remove(&key);
            }
            (Held::Ticket, Ok(PendingActionEventEffect::Scheduled(ticket))) => {
                self.0.insert(key, Entry::Out(ticket));
            }
            (Held::Ticket | Held::Refused, effect) => {
                let refusal = effect
                    .err()
                    .unwrap_or_else(|| cannot_resume_error("pending_actions"));
                self.refuse(key, refusal);
            }
        }
    }

    fn refuse(&mut self, key: (StepIdx, ActionId), refusal: RuntimeError) {
        if !matches!(self.0.get(&key), Some(Entry::Refused(_))) {
            self.0.insert(key, Entry::Refused(refusal));
        }
    }

    pub(crate) fn pending(
        &self,
        pending: &[RecoveredPendingAction],
    ) -> RuntimeResult<Option<RecoveredPendingActionTicket>> {
        let Some((entry, rest)) = pending.split_first() else {
            return Ok(None);
        };
        if !rest.is_empty() {
            return Err(cannot_resume_error("pending_actions"));
        }
        match self.0.get(&(entry.step, entry.action)) {
            Some(Entry::Out(ticket)) => Ok(Some(*ticket)),
            Some(Entry::Refused(refusal)) => Err(refusal.clone()),
            None => Err(cannot_resume_error("pending_actions")),
        }
    }

}

fn reading(
    before: Option<&Entry>,
    effect: &RuntimeResult<PendingActionEventEffect>,
) -> Option<Row> {
    match effect {
        Err(_) => Some(Row::Invalid),
        Ok(PendingActionEventEffect::Scheduled(ticket)) => Some(Row::Scheduled {
            same: before == Some(&Entry::Out(*ticket)),
        }),
        Ok(PendingActionEventEffect::Resolved) => Some(Row::Resolved),
        Ok(PendingActionEventEffect::Irrelevant) => None,
    }
}

const fn held(entry: Option<&Entry>) -> Held {
    match entry {
        None => Held::Nothing,
        Some(Entry::Out(_)) => Held::Ticket,
        Some(Entry::Refused(_)) => Held::Refused,
    }
}

impl ActionAbiRows {
    pub(crate) fn push(&mut self, row: &E, expected: &[(ActionId, WorkflowDigest)]) {
        if self.0.is_ok()
            && let E::ActionScheduledTicket {
                ticket,
                action_abi_digest,
                ..
            }
            | E::ActionCompletedEnvelope {
                ticket,
                action_abi_digest,
                ..
            } = row
        {
            self.0 = super::validate::validate_pending_action_abi(
                ticket.action,
                *action_abi_digest,
                expected,
            );
        }
    }

}

}

