use crate::errors::CoreError;
use crate::ids::WorkflowDigest;
use crate::root_bundle::errors::OwnedRootBundleError;
use crate::workflow::{CompiledInputSlot, CompiledWorkflow, ResourceContract};

#[cfg(test)]
mod mutation_cases_tests;

pub(super) struct Binding {
    digest: WorkflowDigest,
    frame_slot_count: u16,
    input_slots: Vec<CompiledInputSlot>,
    resource_contract: ResourceContract,
    source_metadata: Option<Box<crate::workflow::source_metadata::WorkflowSourceMetadata>>,
}

impl Binding {
    pub(super) fn new(wf: &CompiledWorkflow) -> Result<Self, OwnedRootBundleError> {
        let mut input_slots = Vec::new();
        let count = wf.input_slots().len();
        if input_slots.try_reserve_exact(count).is_err() {
            return Err(OwnedRootBundleError::Checkpoint(
                CoreError::AllocationFailed,
            ));
        }
        input_slots.extend_from_slice(wf.input_slots());

        Ok(Self {
            digest: wf.digest(),
            frame_slot_count: wf.slot_count(),
            input_slots,
            resource_contract: wf.resource_contract(),
            source_metadata: wf.source_metadata().cloned().map(Box::new),
        })
    }

    pub(super) fn workflow_digest(&self) -> WorkflowDigest {
        self.digest
    }

    pub(super) fn slot_count(&self) -> u16 {
        self.frame_slot_count
    }

    pub(super) fn input_slots(&self) -> &[CompiledInputSlot] {
        &self.input_slots
    }

    pub(super) fn resource_contract(&self) -> &ResourceContract {
        &self.resource_contract
    }

    pub(super) fn matches(&self, wf: &CompiledWorkflow) -> bool {
        if self.source_metadata.as_deref() != wf.source_metadata() {
            return false;
        }
        if self.digest != wf.digest() {
            return false;
        }
        if self.frame_slot_count != wf.slot_count() {
            return false;
        }
        if self.input_slots.len() != wf.input_slots().len() {
            return false;
        }
        for (mine, theirs) in self.input_slots.iter().zip(wf.input_slots().iter()) {
            if mine != theirs {
                return false;
            }
        }
        if self.resource_contract != wf.resource_contract() {
            return false;
        }
        true
    }
}
