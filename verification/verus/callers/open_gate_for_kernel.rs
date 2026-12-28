const CALLS: [&str; 1] = ["open_gate_for_kernel::open_gate_for"];

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_registry.rs"]
mod gate_registry {
impl Shard {
    pub(crate) fn open_gate_for(&self, run: RunId) -> Option<GateId> {
        let legacy = self.open_gates.values().find(|open| open.gate.run == run)
            .map(|open| open.gate.id.get());
        let bound = self.bound_open_gates.values()
            .find(|open| open.gate.gate.run == run)
            .map(|open| open.gate.gate.id.get());
        crate::shard::open_gate_for_kernel::open_gate_for(legacy, bound).map(GateId::new)
    }
}
}
