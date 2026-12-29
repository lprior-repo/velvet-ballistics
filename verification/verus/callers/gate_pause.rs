const CALLS: [&str; 3] = ["gate_pause::may_open", "gate_pause::guards", "gate_pause::may_restore"];

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_submission.rs"]
mod gate_submission {
impl Shard {
    fn check_gate_suspendable(&self, run: RunId) -> RuntimeResult<()> {
        self.require_gate_may_open(run, None)
    }

    fn gate_standing(state: RuntimeState) -> crate::shard::helpers::gate_pause::Standing {
        use crate::shard::helpers::gate_pause::Standing;
        match state {
            RuntimeState::Initial | RuntimeState::Running => Standing::Ready,
            RuntimeState::Resumable => Standing::Resting,
            _ => Standing::Other,
        }
    }

    fn require_gate_may_open(
        &self,
        run: RunId,
        bound_to: Option<vb_core::ActionId>,
    ) -> RuntimeResult<()> {
        use crate::shard::helpers::gate_pause::{Pending, may_open};
        let state = self.get_runtime_state_or_running(run);
        let standing = Self::gate_standing(state);
        let pending = match self.pending_action_get(run) {
            None => Pending::Nothing,
            Some(ticket) if Some(ticket.action) == bound_to => Pending::ThisAction,
            Some(_) => Pending::OtherAction,
        };
        may_open(
            bound_to.is_some(),
            standing,
            pending,
            self.pending_timer_get(run).is_some(),
            self.pending_ask_authorities.contains_key(&run),
        )
        .then_some(())
        .ok_or(RuntimeError::GateRunNotSuspendable { run, state })
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_submission_bound/open.rs"]
mod open {
impl Shard {
    fn check_bound_gate_suspendable(
        &self,
        run: RunId,
        action: vb_core::ActionId,
    ) -> RuntimeResult<()> {
        self.require_gate_may_open(run, Some(action))
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_recovery.rs"]
mod gate_recovery {
impl RecoveredGates {
    fn prepare(
        &self,
        shard: &mut Shard,
        run: RunId,
        state: Option<&RunState>,
        boundary: crate::recovery::RecoveredRunBoundary,
    ) -> RuntimeResult<()> {
        if self.is_empty() {
            return Ok(());
        }
        use crate::shard::helpers::gate_pause::Restore;
        let refusal = match self.judge_boundary(boundary) {
            Restore::Allowed => None,
            Restore::OtherWait => {
                Some("recovered run has both an open gate and a suspended boundary")
            }
            Restore::Mixed => Some("recovered run has both legacy and bound open gates"),
        };
        if let Some(error) = refusal {
            return Err(RuntimeError::Recovery {
                error: error.to_string(),
            });
        }
        self.validate_entries(shard, run, state)?;
        self.reserve_slots(shard)
    }

    fn judge_boundary(
        &self,
        boundary: crate::recovery::RecoveredRunBoundary,
    ) -> crate::shard::helpers::gate_pause::Restore {
        use crate::shard::helpers::gate_pause::{Boundary, may_restore};
        let pending = boundary.pending_action_ticket();
        let waits_for = match pending {
            Some(_) => Boundary::Action,
            None if boundary.kind() == crate::recovery::RecoveredRunBoundaryKind::None => {
                Boundary::Nothing
            }
            None => Boundary::TimeOrAnswer,
        };
        may_restore(
            waits_for,
            !self.legacy.is_empty(),
            !self.bound.is_empty(),
            pending.is_none_or(|pending| self.all_guard(pending)),
        )
    }

    fn all_guard(&self, pending: crate::recovery::RecoveredPendingActionTicket) -> bool {
        use crate::shard::helpers::gate_pause::{Guard, guards};
        let ticket = pending.ticket();
        self.bound.iter().all(|open| {
            guards(Guard {
                opened_at: open.opening_seq,
                scheduled_at: pending.event_seq().get(),
                same_run: open.gate.gate.run == ticket.run,
                same_action: open.gate.gate.action == ticket.action,
                attempt: open.gate.binding.attempt,
                run_attempt: ticket.run_attempt,
            })
        })
    }
}
}
