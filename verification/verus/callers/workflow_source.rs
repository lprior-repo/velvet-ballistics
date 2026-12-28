const CALLS: [&str; 3] = ["source_policy::accommodates", "source_policy::consistent", "source_policy::ordered"];

#[path = "crates/vb_core/src/workflow/source_metadata.rs"]
mod source_metadata {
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
}
impl WorkflowSourceMetadata {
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
}
