const CALLS: [&str; 2] = ["gate_preflight::remaining", "gate_preflight::decide"];

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_restore.rs"]
mod gate_restore {
    impl<'a> GatePreflight<'a> {
        fn new(shard: &'a Shard, run: RunId, count: usize) -> RuntimeResult<Self> {
            let capacity = shard.max_open_gates;
            let remaining = gate_preflight::remaining(
                capacity,
                shard.open_gates.len(),
                shard.bound_open_gates.len(),
            );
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
            let registered = self.shard.open_gates.contains_key(&gate.id)
                || self.shard.bound_open_gates.contains_key(&gate.id);
            match gate_preflight::decide(
                registered,
                self.ids.contains(&gate.id),
                self.ids.len(),
                self.remaining,
            ) {
                gate_preflight::Decision::Conflict => {
                    Err(RuntimeError::GateAlreadyOpen { gate: gate.id })
                }
                gate_preflight::Decision::Full => Err(RuntimeError::OpenGateCapacityExceeded {
                    capacity: self.shard.max_open_gates,
                }),
                gate_preflight::Decision::Accept => {
                    self.ids.insert(gate.id);
                    Ok(())
                }
            }
        }
    }
}
