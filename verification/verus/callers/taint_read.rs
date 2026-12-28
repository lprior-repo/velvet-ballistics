const CALLS: [&str; 1] = ["taint_read::classify"];

#[path = "crates/vb_core/src/frame/parts/impl_003_slots_taints.rs"]
mod impl_003_slots_taints_pins {
pub(crate) fn read_taint_cell(
    slot: SlotIdx,
    initialized: Option<bool>,
    marker: Option<Taint>,
) -> CoreResult<Taint> {
    match taint_read::classify(initialized, marker.is_some()) {
        taint_read::Read::Missing => Err(CoreError::SlotOutOfBounds { slot }),
        taint_read::Read::Empty => Err(CoreError::SlotUninitialized { slot }),
        taint_read::Read::Present => marker.ok_or(CoreError::SlotOutOfBounds { slot }),
    }
}

}

#[path = "crates/vb_core/src/frame/parts/impl_003_slots_taints.rs"]
mod impl_003_slots_taints_pins {
impl RunFrame {
    pub fn read_taint(&self, slot: SlotIdx) -> CoreResult<Taint> {
        let cell = self.cells.get(slot.as_usize());
        read_taint_cell(
            slot,
            cell.map(|cell| cell.is_initialized()),
            cell.and_then(|cell| cell.taint()),
        )
    }

}
}

#[path = "crates/vb_runtime/src/engine/execute/budget.rs"]
mod budget_pins {
fn read_policy_taint(run: &RunFrame, policy_slot: SlotIdx) -> RuntimeEngineResult<Taint> {
    match run.read_taint(policy_slot) {
        Ok(taint) => Ok(taint),
        Err(CoreError::SlotUninitialized { .. }) => Ok(Taint::Clean),
        Err(error) => Err(RuntimeEngineError::Core(error)),
    }
}

}
