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
        boundary: crate::recovery::RecoveredRunBoundaryKind,
    ) -> RuntimeResult<()> {
        if self.is_empty() {
            return Ok(());
        }
        if boundary != crate::recovery::RecoveredRunBoundaryKind::None {
            return Err(RuntimeError::Recovery {
                error: "recovered run has both an open gate and a suspended boundary".to_string(),
            });
        }
        if !self.legacy.is_empty() && !self.bound.is_empty() {
            return Err(RuntimeError::Recovery {
                error: "recovered run has both legacy and bound open gates".to_string(),
            });
        }
        self.validate_entries(shard, run, state)?;
        self.reserve_slots(shard)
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
