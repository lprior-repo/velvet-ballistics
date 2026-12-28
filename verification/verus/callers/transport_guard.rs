const CALLS: [&str; 1] = ["transport_guard::clear"];

#[path = "crates/vb_runtime/src/primitives/collect/states.rs"]
mod states_pins {
impl CollectStates {
    pub(crate) fn transport_tables_empty(&self) -> bool {
        super::transport_guard::clear(self.entries.is_empty(), self.lineages.is_empty())
    }

}
}
