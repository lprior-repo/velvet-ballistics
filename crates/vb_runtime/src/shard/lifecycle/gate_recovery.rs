struct RecoveredGates {
    legacy: Vec<OpenGate>,
    bound: Vec<BoundOpenGate>,
}

impl RecoveredGates {
    fn is_empty(&self) -> bool {
        self.legacy.is_empty() && self.bound.is_empty()
    }

    // Validate against the unpublished state and reserve all map slots before
    // acquiring quota. Admission cannot change either gate registry.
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

    fn reserve_slots(&self, shard: &mut Shard) -> RuntimeResult<()> {
        let capacity = shard.max_open_gates;
        shard
            .open_gates
            .try_reserve(self.legacy.len())
            .map_err(|_| RuntimeError::OpenGateCapacityExceeded { capacity })?;
        shard
            .bound_open_gates
            .try_reserve(self.bound.len())
            .map_err(|_| RuntimeError::OpenGateCapacityExceeded { capacity })
    }

    fn publish(self, shard: &mut Shard) {
        for entry in self.legacy {
            shard.open_gates.insert(entry.gate.id, entry);
        }
        for entry in self.bound {
            shard.bound_open_gates.insert(entry.gate.gate.id, entry);
        }
    }
}
