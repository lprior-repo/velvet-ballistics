impl RecoveredGates {
    #[cold]
    fn validate_entries(
        &self,
        shard: &Shard,
        run: RunId,
        state: Option<&RunState>,
    ) -> RuntimeResult<()> {
        let count = self.legacy.len().saturating_add(self.bound.len());
        let mut checks = GatePreflight::new(shard, run, count)?;
        for entry in &self.legacy {
            checks.validate(&entry.gate, "open")?;
        }
        for entry in &self.bound {
            checks.validate(&entry.gate.gate, "bound")?;
            let owner = state
                .or_else(|| shard.run_state_get(run))
                .ok_or(RuntimeError::RunNotFound)?;
            Shard::check_bound_binding(owner, &entry.gate)?;
        }
        Ok(())
    }
}

struct GatePreflight<'a> {
    shard: &'a Shard,
    run: RunId,
    remaining: usize,
    ids: indexmap::IndexSet<GateId>,
}

impl<'a> GatePreflight<'a> {
    fn new(shard: &'a Shard, run: RunId, count: usize) -> RuntimeResult<Self> {
        let capacity = shard.max_open_gates;
        let occupied = shard
            .open_gates
            .len()
            .saturating_add(shard.bound_open_gates.len());
        let remaining = capacity.saturating_sub(occupied);
        let mut ids = indexmap::IndexSet::new();
        ids.try_reserve(count.min(remaining))
            .map_err(|_| RuntimeError::OpenGateCapacityExceeded { capacity })?;
        Ok(Self {
            shard,
            run,
            remaining,
            ids,
        })
    }

    fn validate(&mut self, gate: &ManualGate, kind: &str) -> RuntimeResult<()> {
        if gate.run != self.run {
            return Err(RuntimeError::Recovery {
                error: format!(
                    "recovered {kind} gate {} belongs to a different run",
                    gate.id.get()
                ),
            });
        }
        if self.shard.open_gates.contains_key(&gate.id)
            || self.shard.bound_open_gates.contains_key(&gate.id)
            || self.ids.contains(&gate.id)
        {
            return Err(RuntimeError::GateAlreadyOpen { gate: gate.id });
        }
        if self.ids.len() >= self.remaining {
            return Err(RuntimeError::OpenGateCapacityExceeded {
                capacity: self.shard.max_open_gates,
            });
        }
        self.ids.insert(gate.id);
        Ok(())
    }
}

#[cfg(test)]
impl Shard {
    pub(crate) fn restore_open_gates(
        &mut self,
        run: RunId,
        gates: &[OpenGate],
    ) -> RuntimeResult<()> {
        self.restore_gate_fixture(
            run,
            RecoveredGates {
                legacy: gates.to_vec(),
                bound: Vec::new(),
            },
        )
    }

    pub(crate) fn restore_bound_open_gates(
        &mut self,
        run: RunId,
        gates: &[BoundOpenGate],
    ) -> RuntimeResult<()> {
        self.restore_gate_fixture(
            run,
            RecoveredGates {
                legacy: Vec::new(),
                bound: gates.to_vec(),
            },
        )
    }

    fn restore_gate_fixture(&mut self, run: RunId, gates: RecoveredGates) -> RuntimeResult<()> {
        gates.prepare(
            self,
            run,
            None,
            crate::recovery::RecoveredRunBoundaryKind::None,
        )?;
        gates.publish(self);
        Ok(())
    }
}
