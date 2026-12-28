use crate::ids::SlotIdx;
use crate::root_bundle::errors::{ArenaNode, OwnedRootBundleError};
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStoreCheckpointV1;

use self::arena::{Layout, invariant, node_of, reserve};
mod arena;
mod cursor;
mod precheck;
mod visit_policy;
mod walk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::root_bundle) enum Color {
    White,
    Gray,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::root_bundle) struct State {
    color: Color,
    height: u32,
    taint: Taint,
}

impl State {
    fn white() -> Self {
        Self {
            color: Color::White,
            height: 0,
            taint: Taint::Clean,
        }
    }
}

pub(in crate::root_bundle) struct Graph {
    layout: Layout,
    states: Vec<State>,
}

impl Graph {
    pub(in crate::root_bundle) fn state(
        &self,
        node: ArenaNode,
    ) -> Result<State, OwnedRootBundleError> {
        let index = self.layout.index(node)?;
        self.states.get(index).copied().ok_or(invariant())
    }

    pub(in crate::root_bundle) fn set(
        &mut self,
        node: ArenaNode,
        state: State,
    ) -> Result<(), OwnedRootBundleError> {
        let index = self.layout.index(node)?;
        let slot = self.states.get_mut(index).ok_or(invariant())?;
        *slot = state;
        Ok(())
    }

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

pub(super) fn validate(
    cp: &ValueStoreCheckpointV1,
    roots: &[(SlotIdx, SlotValue, Taint)],
    source_symbols: u32,
) -> Result<Graph, OwnedRootBundleError> {
    precheck::validate(cp)?;

    let layout = Layout::new(cp)?;
    let total = layout.len();
    let states = reserve(total, State::white())?;

    let mut graph = Graph { layout, states };

    for index in 0..source_symbols {
        walk::visit(
            cp,
            &mut graph,
            ArenaNode::Symbol(crate::SymbolId::new(index)),
        )?;
    }

    for (_, value, _) in roots {
        if let Some(node) = node_of(*value) {
            walk::visit(cp, &mut graph, node)?;
        }
    }

    ensure_reachable(&graph)?;

    Ok(graph)
}

pub(super) fn validate_runtime(cp: &ValueStoreCheckpointV1) -> Result<Graph, OwnedRootBundleError> {
    precheck::validate(cp)?;
    let layout = Layout::new(cp)?;
    let total = layout.len();
    let states = reserve(total, State::white())?;
    let mut graph = Graph { layout, states };
    for index in 0..total {
        let node = graph.layout.node(index)?;
        walk::visit(cp, &mut graph, node)?;
    }
    Ok(graph)
}

pub use precheck::checked_edge_work;
fn ensure_reachable(graph: &Graph) -> Result<(), OwnedRootBundleError> {
    for (index, state) in graph.states.iter().enumerate() {
        if state.color == Color::White {
            let node = graph.layout.node(index)?;
            return Err(OwnedRootBundleError::GraphUnreachable { node });
        }
    }
    Ok(())
}

/// Bytes, edges and the height of every list and object of a stored value store.
pub(crate) struct Measured {
    pub(crate) bytes: u64,
    pub(crate) edges: u64,
    pub(crate) list_heights: Vec<u32>,
    pub(crate) object_heights: Vec<u32>,
}

pub(super) fn measure(cp: &ValueStoreCheckpointV1) -> Result<Measured, OwnedRootBundleError> {
    let graph = validate_runtime(cp)?;
    let (bytes, edges) = precheck::usage(cp)?;
    let mut list_heights = reserve(cp.lists.len(), 0)?;
    let mut object_heights = reserve(cp.objects.len(), 0)?;
    for (index, state) in graph.states.iter().enumerate() {
        let slot = match graph.layout.node(index)? {
            ArenaNode::List(id) => list_heights.get_mut(position(id.get())?),
            ArenaNode::Object(id) => object_heights.get_mut(position(id.get())?),
            ArenaNode::Symbol(_) | ArenaNode::Blob(_) => continue,
        };
        *slot.ok_or(invariant())? = state.height;
    }
    Ok(Measured {
        bytes,
        edges,
        list_heights,
        object_heights,
    })
}

fn position(id: u32) -> Result<usize, OwnedRootBundleError> {
    usize::try_from(id).map_err(|_| invariant())
}
