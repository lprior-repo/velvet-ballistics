#![forbid(unsafe_code)]

use super::{CompiledWorkflow, WorkflowError, WorkflowParts, source_metadata};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowIrV2 {
    pub wire_version: u16,
    pub parts: WorkflowParts,
    pub symbol_payloads: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionedWorkflowParts {
    V1(WorkflowParts),
    V2(WorkflowIrV2),
}

impl CompiledWorkflow {
    pub fn try_from_parts_with_symbols(
        parts: WorkflowParts,
        symbol_payloads: Box<[Box<str>]>,
    ) -> Result<Self, WorkflowError> {
        let metadata = Self::validate_bound_metadata(&parts, symbol_payloads)?;
        let workflow = Self::try_from_parts(parts)?;
        Self::attach_bound_metadata(workflow, metadata)
    }

    pub fn try_from_concurrent_parts_with_symbols(
        parts: WorkflowParts,
        symbol_payloads: Box<[Box<str>]>,
    ) -> Result<Self, WorkflowError> {
        let metadata = Self::validate_bound_metadata(&parts, symbol_payloads)?;
        let workflow = Self::try_from_concurrent_parts(parts)?;
        Self::attach_bound_metadata(workflow, metadata)
    }

    fn validate_bound_metadata(
        parts: &WorkflowParts,
        symbol_payloads: Box<[Box<str>]>,
    ) -> Result<source_metadata::WorkflowSourceMetadata, WorkflowError> {
        let secret_requirements = Box::new([]);
        let metadata =
            source_metadata::WorkflowSourceMetadata::try_new(symbol_payloads, secret_requirements)
                .map_err(|source| WorkflowError::InvalidSymbolMetadata { source })?;
        metadata
            .validate_symbols_count(parts.symbols_count)
            .map_err(|source| WorkflowError::InvalidSymbolMetadata { source })?;
        Ok(metadata)
    }

    fn attach_bound_metadata(
        mut workflow: Self,
        metadata: source_metadata::WorkflowSourceMetadata,
    ) -> Result<Self, WorkflowError> {
        if workflow
            .source_metadata()
            .is_some_and(|existing| existing.symbols() != metadata.symbols())
        {
            return Err(WorkflowError::SourceMetadata {
                detail: "bound symbol payloads do not match source metadata".into(),
            });
        }
        workflow.source_symbols = Some(metadata);
        Ok(workflow)
    }

    #[must_use]
    pub fn to_versioned_parts(&self) -> VersionedWorkflowParts {
        let parts = self.to_parts();
        if let Some(metadata) = self.source_symbols.as_ref() {
            VersionedWorkflowParts::V2(WorkflowIrV2 {
                wire_version: 2,
                parts,
                symbol_payloads: Box::from(metadata.symbols()),
            })
        } else {
            VersionedWorkflowParts::V1(parts)
        }
    }

    #[must_use]
    pub fn symbol_payloads(&self) -> Option<&[Box<str>]> {
        self.source_symbols
            .as_ref()
            .map(source_metadata::WorkflowSourceMetadata::symbols)
    }
}

#[cfg(test)]
#[path = "bound_symbols_tests.rs"]
mod tests;
