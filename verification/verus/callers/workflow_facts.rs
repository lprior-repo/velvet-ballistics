const CALLS: [&str; 3] = ["fact_policy::readable", "fact_policy::compatible_kinds", "fact_policy::conflicts"];

#[path = "crates/vb_core/src/workflow/slot_flow/mod.rs"]
mod slot_flow {
impl Context<'_> {
    fn read(&self, slot: SlotIdx) -> FlowResult<Fact> {
        let fact = self.peek(slot)?;
        if !fact_policy::readable(self.checking, fact.absent) {
            return Err(self.error(Some(slot), SlotFlowFailure::UninitializedRead));
        }
        Ok(fact)
    }
}
impl Context<'_> {
    fn require(&self, fact: Fact, allowed: u16) -> FlowResult<()> {
        if !fact_policy::compatible_kinds(self.checking, fact.kinds, allowed, Fact::DYNAMIC) {
            return Err(self.error(None, SlotFlowFailure::IncompatibleType));
        }
        Ok(())
    }
}
}

#[path = "crates/vb_core/src/workflow/slot_flow/concurrent_values.rs"]
mod concurrent_values {
pub(super) fn lane_result(node: &CompiledNode, input: &[Fact], checking: bool) -> FlowResult<Fact> {
    match &node.kind {
        K::ConcurrentLaneEnd {
            result: Some(slot), ..
        } => {
            let fact = input
                .get(slot.as_usize())
                .copied()
                .ok_or_else(|| failure(node.id, Some(*slot), InvalidReference))?;
            if !super::super::fact_policy::readable(checking, fact.absent) {
                return Err(failure(node.id, Some(*slot), UninitializedRead));
            }
            Ok(fact)
        }
        K::ConcurrentLaneEnd { result: None, .. } => Ok(Fact::assigned(Fact::NULL)),
        _ => Err(failure(node.id, None, UnsupportedSemantics)),
    }
}
}

#[path = "crates/vb_core/src/workflow/slot_flow/facts.rs"]
mod facts {
pub(super) fn constant_conflict(prior: Fact, next: Fact) -> bool {
    super::fact_policy::conflicts(prior.kinds, next.kinds)
}
}
