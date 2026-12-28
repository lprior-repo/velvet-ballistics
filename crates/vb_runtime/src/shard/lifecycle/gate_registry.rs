
impl Shard {
    pub(crate) fn open_gate_for(&self, run: RunId) -> Option<GateId> {
        let legacy = self.open_gates
            .values()
            .find(|open| open.gate.run == run)
            .map(|open| open.gate.id.get());
        let bound = self.bound_open_gates
                    .values()
                    .find(|open| open.gate.gate.run == run)
                    .map(|open| open.gate.gate.id.get());
        crate::shard::open_gate_for_kernel::open_gate_for(legacy, bound).map(GateId::new)
    }

    pub(crate) fn open_gate_count(&self, run: RunId) -> u64 {
        let legacy = self
            .open_gates
            .values()
            .filter(|open| open.gate.run == run)
            .fold(0u64, |count, _| count.saturating_add(1));
        self.bound_open_gates
            .values()
            .filter(|open| open.gate.gate.run == run)
            .fold(legacy, |count, _| count.saturating_add(1))
    }

    pub(crate) fn retire_run_gates(&mut self, run: RunId) {
        self.open_gates.retain(|_, open| open.gate.run != run);
        self.bound_open_gates
            .retain(|_, open| open.gate.gate.run != run);
    }

    fn reserve_open_gate_slot(&mut self) -> RuntimeResult<()> {
        let total = self
            .open_gates
            .len()
            .saturating_add(self.bound_open_gates.len());
        if total >= self.max_open_gates {
            return Err(RuntimeError::OpenGateCapacityExceeded {
                capacity: self.max_open_gates,
            });
        }
        self.open_gates
            .try_reserve(1)
            .map_err(|_| RuntimeError::OpenGateCapacityExceeded {
                capacity: self.max_open_gates,
            })?;
        self.bound_open_gates
            .try_reserve(1)
            .map_err(|_| RuntimeError::OpenGateCapacityExceeded {
                capacity: self.max_open_gates,
            })
    }
}
