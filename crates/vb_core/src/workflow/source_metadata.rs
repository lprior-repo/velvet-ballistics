#![forbid(unsafe_code)]

use crate::ids::{SlotIdx, SymbolId};
use crate::limits::{MAX_SYMBOL_BYTES_PER_VALUE, MAX_VALUES_PER_RUN};
use serde::{Deserialize, Serialize};
use thiserror::Error;
#[path = "source_metadata/prefix.rs"]
mod prefix;
pub(crate) mod resources;
#[path = "source_metadata/wire.rs"]
mod wire;
pub use prefix::seed_source_symbols;
pub mod secrets;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledSecretRequirement {
    alias: SymbolId,
    requirement: SymbolId,
    slot: Option<SlotIdx>,
}

impl CompiledSecretRequirement {
    #[must_use]
    pub const fn alias(self) -> SymbolId {
        self.alias
    }

    #[must_use]
    pub const fn requirement(self) -> SymbolId {
        self.requirement
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "wire::MetadataWire", into = "wire::MetadataWire")]
pub struct WorkflowSourceMetadata {
    symbols: Box<[Box<str>]>,
    secret_requirements: Box<[CompiledSecretRequirement]>,
    symbols_count: u32,
    symbol_bytes: u64,
}

impl WorkflowSourceMetadata {
    pub fn try_new(
        symbols: Box<[Box<str>]>,
        secret_requirements: Box<[CompiledSecretRequirement]>,
    ) -> Result<Self, SourceMetadataError> {
        if !super::source_policy::accommodates(secret_requirements.len(), symbols.len()) {
            return Err(SourceMetadataError::TooManyRequirements {
                count: secret_requirements.len(),
                symbols: symbols.len(),
            });
        }
        let (symbols_count, symbol_bytes) = validate_symbols(&symbols)?;
        validate_requirements(&symbols, &secret_requirements)?;
        Ok(Self {
            symbols,
            secret_requirements,
            symbols_count,
            symbol_bytes,
        })
    }

    #[must_use]
    pub fn empty() -> Self {
        Self {
            symbols: Box::default(),
            secret_requirements: Box::default(),
            symbols_count: 0,
            symbol_bytes: 0,
        }
    }

    #[must_use]
    pub fn symbols(&self) -> &[Box<str>] {
        &self.symbols
    }

    #[must_use]
    pub fn symbol(&self, id: SymbolId) -> Option<&str> {
        let index = usize::try_from(id.get()).ok()?;
        self.symbols.get(index).map(Box::as_ref)
    }

    #[must_use]
    pub const fn symbols_count(&self) -> u32 {
        self.symbols_count
    }

    #[must_use]
    pub const fn symbol_bytes(&self) -> u64 {
        self.symbol_bytes
    }

    #[must_use]
    pub fn secret_requirements(&self) -> &[CompiledSecretRequirement] {
        &self.secret_requirements
    }

    pub fn validate_symbols_count(&self, declared: u32) -> Result<(), SourceMetadataError> {
        if !super::source_policy::consistent(declared, self.symbols_count) {
            return Err(SourceMetadataError::SymbolCountMismatch {
                declared,
                actual: self.symbols_count,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretNameRole {
    Alias,
    Requirement,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SourceMetadataError {
    #[error("source symbol count {count} exceeds the arena limit {max}")]
    TooManySymbols { count: usize, max: usize },
    #[error("source symbol index or count cannot be represented")]
    SymbolIndexOverflow,
    #[error("source symbol {id:?} has {bytes} bytes, exceeding {max}")]
    SymbolTooLong {
        id: SymbolId,
        bytes: usize,
        max: usize,
    },
    #[error("source symbol byte accounting overflowed")]
    SymbolBytesOverflow,
    #[error("source metadata validation scratch allocation failed")]
    ValidationAllocationFailed,
    #[error("source symbols {first:?} and {duplicate:?} have identical bytes")]
    DuplicateSymbol {
        first: SymbolId,
        duplicate: SymbolId,
    },
    #[error("source requirement count {count} exceeds symbol count {symbols}")]
    TooManyRequirements { count: usize, symbols: usize },
    #[error("secret {role:?} name {name:?} is outside the source symbol table")]
    RequirementNameOutOfBounds {
        role: SecretNameRole,
        name: SymbolId,
    },
    #[error("secret {role:?} name {name:?} is empty")]
    EmptyRequirementName {
        role: SecretNameRole,
        name: SymbolId,
    },
    #[error("secret requirement aliases are not strictly increasing: {previous:?}, {name:?}")]
    RequirementsNotStrictlyOrdered { previous: SymbolId, name: SymbolId },
    #[error("declared symbol count {declared} differs from payload count {actual}")]
    SymbolCountMismatch { declared: u32, actual: u32 },
}

fn validate_symbols(symbols: &[Box<str>]) -> Result<(u32, u64), SourceMetadataError> {
    if !super::source_policy::accommodates(symbols.len(), MAX_VALUES_PER_RUN) {
        return Err(SourceMetadataError::TooManySymbols {
            count: symbols.len(),
            max: MAX_VALUES_PER_RUN,
        });
    }
    let count =
        u32::try_from(symbols.len()).map_err(|_| SourceMetadataError::SymbolIndexOverflow)?;
    let mut ordered: Vec<(SymbolId, &str)> = Vec::new();
    ordered
        .try_reserve_exact(symbols.len())
        .map_err(|_| SourceMetadataError::ValidationAllocationFailed)?;
    let mut total_bytes = 0_u64;
    for (index, payload) in symbols.iter().enumerate() {
        let id = SymbolId::new(
            u32::try_from(index).map_err(|_| SourceMetadataError::SymbolIndexOverflow)?,
        );
        if !super::source_policy::accommodates(payload.len(), MAX_SYMBOL_BYTES_PER_VALUE) {
            return Err(SourceMetadataError::SymbolTooLong {
                id,
                bytes: payload.len(),
                max: MAX_SYMBOL_BYTES_PER_VALUE,
            });
        }
        let bytes =
            u64::try_from(payload.len()).map_err(|_| SourceMetadataError::SymbolBytesOverflow)?;
        total_bytes = total_bytes
            .checked_add(bytes)
            .ok_or(SourceMetadataError::SymbolBytesOverflow)?;
        ordered.push((id, payload.as_ref()));
    }
    validate_unique_symbols(&mut ordered)?;
    Ok((count, total_bytes))
}

fn validate_unique_symbols(ordered: &mut [(SymbolId, &str)]) -> Result<(), SourceMetadataError> {
    ordered.sort_unstable_by(|left, right| left.1.cmp(right.1).then_with(|| left.0.cmp(&right.0)));
    for pair in ordered.windows(2) {
        if let [left, right] = pair
            && left.1 == right.1
        {
            return Err(SourceMetadataError::DuplicateSymbol {
                first: left.0,
                duplicate: right.0,
            });
        }
    }
    Ok(())
}

fn validate_requirements(
    symbols: &[Box<str>],
    requirements: &[CompiledSecretRequirement],
) -> Result<(), SourceMetadataError> {
    let mut previous: Option<SymbolId> = None;
    for requirement in requirements {
        let name = requirement.alias();
        validate_requirement_name(symbols, name, SecretNameRole::Alias)?;
        validate_requirement_name(
            symbols,
            requirement.requirement(),
            SecretNameRole::Requirement,
        )?;
        if let Some(previous) = previous
            && !super::source_policy::ordered(previous.get(), name.get())
        {
            return Err(SourceMetadataError::RequirementsNotStrictlyOrdered { previous, name });
        }
        previous = Some(name);
    }
    Ok(())
}

fn validate_requirement_name(
    symbols: &[Box<str>],
    name: SymbolId,
    role: SecretNameRole,
) -> Result<(), SourceMetadataError> {
    let index = usize::try_from(name.get())
        .map_err(|_| SourceMetadataError::RequirementNameOutOfBounds { role, name })?;
    let payload = symbols
        .get(index)
        .ok_or(SourceMetadataError::RequirementNameOutOfBounds { role, name })?;
    if payload.is_empty() {
        return Err(SourceMetadataError::EmptyRequirementName { role, name });
    }
    Ok(())
}

#[cfg(test)]
#[path = "source_metadata/tests.rs"]
mod tests;
