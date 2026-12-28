mod binding;
mod bundle_limits;
pub mod errors;
mod graph;
mod roots;
mod runtime_store;
pub use runtime_store::validate_runtime_store;
mod taint;
mod validation;

pub use errors::{ArenaNode, OwnedRootBundleError, ValueKind};
pub use graph::checked_edge_work;
pub use validation::checked_arena_count;

use crate::errors::CoreError;
use crate::ids::{SlotIdx, WorkflowDigest};
use crate::limits::MAX_VALUE_DEPTH;
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStoreCheckpointV1;
use crate::workflow::{CompiledInputSlot, CompiledWorkflow, ResourceContract};

use binding::Binding;
mod source_prefix;

pub(crate) use graph::Measured;

/// Measure a stored value store, or say which limit of a live store it passes.
pub(crate) fn measure(checkpoint: &ValueStoreCheckpointV1) -> Result<Measured, CoreError> {
    graph::measure(checkpoint).map_err(|error| match error {
        OwnedRootBundleError::Checkpoint(error) => error,
        OwnedRootBundleError::GraphDepth { .. } => CoreError::BudgetExceeded {
            budget: "value_depth",
            limit: u64::from(MAX_VALUE_DEPTH),
        },
        OwnedRootBundleError::GraphEdgeWorkExceeded { limit, .. } => CoreError::BudgetExceeded {
            budget: "value_edges",
            limit,
        },
        _ => CoreError::InternalInvariantViolation {
            reason: "value_store_graph".into(),
        },
    })
}

pub struct OwnedRootBundle {
    binding: Binding,
    checkpoint: ValueStoreCheckpointV1,
    roots: Vec<(SlotIdx, SlotValue, Taint)>,
}

impl OwnedRootBundle {
    pub fn new(
        mut roots: Box<[(SlotIdx, SlotValue, Taint)]>,
        mut checkpoint: ValueStoreCheckpointV1,
        workflow: &CompiledWorkflow,
    ) -> Result<Self, OwnedRootBundleError> {
        validation::preflight(&checkpoint, workflow)?;
        if let Some(metadata) = workflow.source_metadata() {
            source_prefix::relocate(&mut roots, &mut checkpoint, Some(metadata))
                .map_err(OwnedRootBundleError::Checkpoint)?;
            validation::preflight(&checkpoint, workflow)?;
        }
        crate::workflow::source_metadata::secrets::validate_roots(workflow, &roots)
            .map_err(OwnedRootBundleError::Checkpoint)?;
        let mut roots = roots::fill_defaults(roots, workflow, &mut checkpoint)?;
        crate::workflow::source_metadata::secrets::validate_runtime_roots(workflow, &roots)
            .map_err(OwnedRootBundleError::Checkpoint)?;
        validation::preflight(&checkpoint, workflow)?;
        roots::validate(&roots, workflow, &checkpoint)?;
        if workflow.source_metadata().is_none() {
            source_prefix::relocate(&mut roots, &mut checkpoint, None)
                .map_err(OwnedRootBundleError::Checkpoint)?;
            validation::preflight(&checkpoint, workflow)?;
        }
        let graph = graph::validate(
            &checkpoint,
            &roots,
            workflow
                .source_metadata()
                .map_or(0, |metadata| metadata.symbols_count()),
        )?;
        taint::validate(&roots, &graph)?;
        drop(graph);

        let binding = Binding::new(workflow)?;

        let canonical = canonicalize(roots, workflow.slot_count())?;

        Ok(Self {
            binding,
            checkpoint,
            roots: canonical,
        })
    }

    pub fn digest(&self) -> WorkflowDigest {
        self.binding.workflow_digest()
    }

    pub fn frame_slot_count(&self) -> u16 {
        self.binding.slot_count()
    }

    pub fn input_slots(&self) -> &[CompiledInputSlot] {
        self.binding.input_slots()
    }

    pub fn resource_contract(&self) -> &ResourceContract {
        self.binding.resource_contract()
    }

    pub fn checkpoint(&self) -> &ValueStoreCheckpointV1 {
        &self.checkpoint
    }

    pub fn input_slot_count(&self) -> usize {
        self.roots.len()
    }

    pub fn roots(&self) -> &[(SlotIdx, SlotValue, Taint)] {
        &self.roots
    }

    pub fn has_root(&self, slot: SlotIdx) -> bool {
        self.root(slot).is_some()
    }

    pub fn root(&self, slot: SlotIdx) -> Option<(SlotValue, Taint)> {
        let idx = slot.get();
        let pos = self
            .roots
            .binary_search_by_key(&idx, |(s, _, _)| s.get())
            .ok()?;
        self.roots
            .get(pos)
            .map(|(_, value, taint)| (*value, *taint))
    }

    pub fn matches_workflow(&self, wf: &CompiledWorkflow) -> bool {
        self.binding.matches(wf)
    }
}

fn canonicalize(
    roots: Box<[(SlotIdx, SlotValue, Taint)]>,
    frame_slot_count: u16,
) -> Result<Vec<(SlotIdx, SlotValue, Taint)>, OwnedRootBundleError> {
    let slot_count = usize::from(frame_slot_count);
    let mut map: Vec<Option<(SlotIdx, SlotValue, Taint)>> = Vec::new();
    map.try_reserve_exact(slot_count)
        .map_err(|_| OwnedRootBundleError::Checkpoint(CoreError::AllocationFailed))?;
    map.resize_with(slot_count, || None);

    fill_slot_map(&mut map, &roots)?;

    let mut canonical = roots.into_vec();
    canonical.clear();
    canonical.extend(map.into_iter().flatten());

    Ok(canonical)
}

fn fill_slot_map(
    map: &mut [Option<(SlotIdx, SlotValue, Taint)>],
    roots: &[(SlotIdx, SlotValue, Taint)],
) -> Result<(), OwnedRootBundleError> {
    for (slot, value, taint) in roots.iter() {
        let idx = usize::from(slot.get());
        let entry = map.get_mut(idx).ok_or(OwnedRootBundleError::Checkpoint(
            CoreError::InternalInvariantViolation {
                reason: "owned_root_canonicalize".into(),
            },
        ))?;
        *entry = Some((*slot, *value, *taint));
    }
    Ok(())
}
