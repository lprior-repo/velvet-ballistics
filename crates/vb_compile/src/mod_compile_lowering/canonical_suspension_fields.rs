use super::super::part_02::resolve_slot_reference_scoped;
use super::*;
use crate::mod_compile_errors::CompileErrors;

pub(in crate::mod_compile_lowering) fn resolve_suspension_slot(
    text: &str,
    index: usize,
    field: &'static str,
    scope: CanonicalScope<'_>,
    builder: &mut SlotCompiler,
) -> Result<SlotIdx, CompileErrors> {
    if text.starts_with('$') {
        resolve_slot_reference_scoped(text, scope).map_err(|e| CompileErrors(vec![e]))
    } else {
        Ok(builder
            .numeric_literal_slot(text, index, field)
            .map_err(|e| CompileErrors(vec![e]))?)
    }
}

pub(in crate::mod_compile_lowering) fn resolve_optional_suspension_slot(
    text: Option<&str>,
    index: usize,
    field: &'static str,
    scope: CanonicalScope<'_>,
    builder: &mut SlotCompiler,
) -> Result<Option<SlotIdx>, CompileErrors> {
    match text {
        Some(value) if value.starts_with('$') => resolve_slot_reference_scoped(value, scope)
            .map(Some)
            .map_err(|e| CompileErrors(vec![e])),
        Some(value) => Ok(builder
            .numeric_literal_slot(value, index, field)
            .map(Some)
            .map_err(|e| CompileErrors(vec![e]))?),
        None => Ok(None),
    }
}
