const CALLS: [&str; 1] = ["visit_policy::classify"];

#[path = "crates/vb_core/src/root_bundle/graph.rs"]
mod graph {
impl Graph {
    pub(in crate::root_bundle) fn descendant_taint(
        &self,
        value: SlotValue,
    ) -> Result<Taint, OwnedRootBundleError> {
        match node_of(value) {
            None => Ok(Taint::Clean),
            Some(node) => {
                let state = self.state(node)?;
                if !matches!(
                    visit_policy::classify(state.color == Color::Black, state.color == Color::Gray),
                    visit_policy::Child::Reuse
                ) {
                    return Err(invariant());
                }
                Ok(state.taint)
            }
        }
    }
}
}

#[path = "crates/vb_core/src/root_bundle/graph/walk.rs"]
mod walk {
fn process_child(
    graph: &mut Graph,
    stack: &mut Vec<Frame>,
    child_node: ArenaNode,
) -> Result<(), OwnedRootBundleError> {
    let child_state = graph.state(child_node)?;

    use super::visit_policy::Child;
    match super::visit_policy::classify(
        child_state.color == Color::Black,
        child_state.color == Color::Gray,
    ) {
        Child::Reuse => absorb_black_child(stack, child_state)?,
        Child::RejectCycle => return Err(OwnedRootBundleError::GraphCycle { node: child_node }),
        Child::Descend => handle_white(graph, stack, child_node)?,
    }

    Ok(())
}
}
