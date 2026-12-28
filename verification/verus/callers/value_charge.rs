const CALLS: [&str; 5] = ["charge::within", "value_store::within", "charge::entry_bytes", "charge::height_over", "value_store::height_over"];

#[path = "crates/vb_core/src/value_store/usage.rs"]
mod usage {
pub fn text_bytes(len: usize) -> u64 {
    entry_bytes(ENTRY_BYTES, checked_len_to_u64(len), 1)
}

pub fn list_bytes(items: usize) -> u64 {
    entry_bytes(ENTRY_BYTES, checked_len_to_u64(items), LIST_ITEM_BYTES)
}

pub fn object_bytes(fields: usize) -> u64 {
    entry_bytes(
        OBJECT_ENTRY_BYTES,
        checked_len_to_u64(fields),
        OBJECT_FIELD_BYTES,
    )
}

pub(crate) fn checked_store_bytes(used: u64, added: u64) -> CoreResult<u64> {
    within(used, added, MAX_VALUE_STORE_BYTES).ok_or(CoreError::BudgetExceeded {
        budget: "value_store_bytes",
        limit: MAX_VALUE_STORE_BYTES,
    })
}

}

#[path = "crates/vb_core/src/value_store/usage.rs"]
mod usage {
impl Usage {
    fn charge(
        &self,
        bytes: u64,
        edges: u64,
        children: impl Iterator<Item = SlotValue>,
    ) -> CoreResult<Charge> {
        let bytes = checked_store_bytes(self.bytes, bytes)?;
        let edges =
            within(self.edges, edges, MAX_VALUE_EDGES).ok_or(CoreError::BudgetExceeded {
                budget: "value_edges",
                limit: MAX_VALUE_EDGES,
            })?;
        let deepest = children.map(|value| self.height(value)).max().unwrap_or(0);
        let height = height_over(deepest, MAX_VALUE_DEPTH).ok_or(CoreError::BudgetExceeded {
            budget: "value_depth",
            limit: u64::from(MAX_VALUE_DEPTH),
        })?;
        Ok(Charge {
            bytes,
            edges,
            height,
        })
    }

}
}

#[path = "crates/vb_core/src/root_bundle/graph/walk/frame.rs"]
mod frame {
impl Frame {
    pub(super) fn checked_height(&self) -> Result<u32, OwnedRootBundleError> {
        height_over(self.max_child_height, MAX_VALUE_DEPTH).ok_or(
            OwnedRootBundleError::GraphDepth {
                node: self.node,
                depth: self.max_child_height.saturating_add(1),
            },
        )
    }

}
}

#[path = "crates/vb_core/src/root_bundle/graph/walk.rs"]
mod walk {
fn push_container(
    graph: &mut Graph,
    stack: &mut Vec<Frame>,
    child_node: ArenaNode,
) -> Result<(), OwnedRootBundleError> {
    let open = u32::try_from(stack.len()).map_err(|_| invariant())?;
    height_over(open, MAX_VALUE_DEPTH).ok_or(OwnedRootBundleError::GraphDepth {
        node: child_node,
        depth: open.saturating_add(1),
    })?;

    init_root_stack(graph, child_node)?;
    stack.push(Frame::new(child_node));
    Ok(())
}

}

#[path = "crates/vb_core/src/root_bundle/graph/precheck.rs"]
mod precheck {
pub fn checked_edge_work(current: u64, additional: u64) -> Result<u64, Error> {
    let edges = current
        .checked_add(additional)
        .ok_or(Error::GraphEdgeWorkOverflow)?;
    within(current, additional, MAX_VALUE_EDGES).ok_or(Error::GraphEdgeWorkExceeded {
        edges,
        limit: MAX_VALUE_EDGES,
    })
}

}

#[path = "crates/vb_runtime/src/shard/value_reservation.rs"]
mod value_reservation {
impl ValueReservations {
    pub(crate) fn admit(&self, run: RunId, bytes: u64) -> RuntimeResult<u64> {
        if self.runs.contains_key(&run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        within(self.reserved, bytes, self.limit).ok_or(RuntimeError::ResourceQuotaExceeded {
            resource: RESOURCE,
            requested: self.reserved.saturating_add(bytes),
            available: self.limit,
        })
    }

}
}
