pub use crate::limits::YamlLimits;
use crate::mod_compile_errors::{CompileError, CompileErrors};
use crate::mod_compile_validation::{
    canonical_yaml_error, checked_utf8, reject_duplicate_mapping_keys, single_document,
    validate_canonical_workflow_document_shape, validate_strict_profile,
    validate_workflow_document_shape,
};
use crate::{ast, control_flow, references, schema, strict_yaml, type_taint};
use saphyr::{LoadableYamlNode, Yaml};
use vb_core::{
    AccessorProgram, ActionContract, CompiledWorkflow, ConstValue, Idempotency, RetrySafety,
    SideEffect, WorkflowDigest, WorkflowParts,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YamlCompiler {
    limits: YamlLimits,
}
impl YamlCompiler {
    #[must_use]
    pub const fn new(limits: YamlLimits) -> Self {
        Self { limits }
    }

    pub fn compile(&self, source: &[u8]) -> Result<CompiledWorkflow, CompileErrors> {
        let text = checked_utf8(source, self.limits).map_err(|e| CompileErrors(vec![e]))?;
        let source = crate::parse_workflow_source_with_limits(text, &self.limits)
            .map_err(|e| CompileErrors(vec![canonical_yaml_error(e)]))?;
        self.enforce_canonical_document_validations(text)?;
        crate::mod_compile_lowering::compile_source(&source)
    }

    fn enforce_canonical_document_validations(&self, text: &str) -> Result<(), CompileErrors> {
        let docs = saphyr::Yaml::load_from_str(text)
            .map_err(|e| CompileErrors(vec![CompileError::Parse(e)]))?;
        let doc = single_document(&docs).map_err(|e| CompileErrors(vec![e]))?;
        validate_strict_profile(doc, self.limits).map_err(|e| CompileErrors(vec![e]))?;
        validate_canonical_workflow_document_shape(doc).map_err(|e| CompileErrors(vec![e]))?;
        schema::validate_input_schemas(doc)?;
        Ok(())
    }

    pub fn parse_ast(&self, source: &[u8]) -> Result<ast::WorkflowAst, CompileErrors> {
        let text = checked_utf8(source, self.limits).map_err(|e| CompileErrors(vec![e]))?;
        if let Err(error) =
            crate::yaml_profile::validate_yaml_profile_with_limits(text, &self.limits)
        {
            if crate::mod_compile_validation::yaml_error_category(&error) != "limit_exceeded" {
                strict_yaml::reject_unsupported_profile_events(text)
                    .map_err(|e| CompileErrors(vec![e]))?;
                reject_duplicate_mapping_keys(text).map_err(|e| CompileErrors(vec![e]))?;
            }
            return Err(CompileErrors(vec![canonical_yaml_error(error)]));
        }
        strict_yaml::reject_unsupported_profile_events(text).map_err(|e| CompileErrors(vec![e]))?;
        reject_duplicate_mapping_keys(text).map_err(|e| CompileErrors(vec![e]))?;
        let docs =
            Yaml::load_from_str(text).map_err(|e| CompileErrors(vec![CompileError::Parse(e)]))?;
        let doc = single_document(&docs).map_err(|e| CompileErrors(vec![e]))?;
        validate_strict_profile(doc, self.limits).map_err(|e| CompileErrors(vec![e]))?;
        validate_workflow_document_shape(doc).map_err(|e| CompileErrors(vec![e]))?;
        schema::validate_input_schemas(doc)?;
        let ast = ast::parse_workflow_ast(text, doc).map_err(|e| CompileErrors(vec![e]))?;
        references::validate_workflow_ast(&ast)?;
        type_taint::validate_workflow_ast(&ast)?;
        control_flow::validate_workflow_ast(&ast)?;
        Ok(ast)
    }
}
impl Default for YamlCompiler {
    fn default() -> Self {
        Self::new(YamlLimits::default())
    }
}
pub fn compile_workflow(source: &[u8]) -> Result<CompiledWorkflow, CompileErrors> {
    YamlCompiler::default().compile(source)
}
pub fn compile_workflow_with_contracts(
    source: &[u8],
    contracts: &[ActionContract],
) -> Result<CompiledWorkflow, CompileErrors> {
    let workflow = compile_workflow(source)?;
    let parts = workflow.to_parts();
    vb_validate::shared::validate_with_contracts(&parts, contracts)
        .map_err(|e| CompileErrors(vec![e.into()]))?;
    check_idempotency_gates(contracts)?;
    Ok(workflow)
}

pub fn build_slot_layout(parts: &WorkflowParts) -> u16 {
    parts.slot_count
}

pub fn build_accessor_table(parts: &WorkflowParts) -> &[AccessorProgram] {
    &parts.accessors
}

pub fn build_constant_pool(parts: &WorkflowParts) -> &[ConstValue] {
    &parts.constants
}
pub fn compute_compiled_digest(source: &[u8]) -> WorkflowDigest {
    WorkflowDigest::from_bytes(blake3::hash(source).into())
}

pub fn emit_compiled_artifact(workflow: &CompiledWorkflow) -> Result<Box<[u8]>, CompileErrors> {
    let parts = workflow.to_parts();
    postcard::to_allocvec(&parts)
        .map(std::vec::Vec::into_boxed_slice)
        .map_err(|error| {
            CompileErrors(vec![CompileError::ExpressionLoweringUnsupported {
                feature: format!("postcard serialization failed: {error}").into_boxed_str(),
            }])
        })
}

pub fn is_compile_idempotency_gate_accepted(contract: &ActionContract) -> bool {
    matches!(
        (
            contract.side_effect,
            contract.retry_safety,
            contract.idempotency,
        ),
        (SideEffect::None, _, _)
            | (
                _,
                RetrySafety::Safe | RetrySafety::KeyRequired,
                Idempotency::IdempotentExternal,
            )
    )
}

pub fn check_idempotency_gates(contracts: &[ActionContract]) -> Result<(), CompileErrors> {
    let mut errors = Vec::new();
    let mut i = 0;
    while i < contracts.len() {
        let Some(contract) = contracts.get(i) else {
            break;
        };
        if is_compile_idempotency_gate_accepted(contract) {
            i = match i.checked_add(1) {
                Some(next) => next,
                None => break,
            };
            continue;
        }
        if contract.retry_safety == RetrySafety::Unsafe {
            errors.push(CompileError::IdempotencyViolation {
                action: contract.id,
                side_effect: contract.side_effect,
                reason: Box::from("side-effecting action declares RetrySafety::Unsafe"),
            });
            i = match i.checked_add(1) {
                Some(next) => next,
                None => break,
            };
            continue;
        }
        if contract.idempotency == Idempotency::AtLeastOnceExternal {
            errors.push(CompileError::IdempotencyViolation {
                action: contract.id,
                side_effect: contract.side_effect,
                reason: Box::from(
                    "side-effecting action declares Idempotency::AtLeastOnceExternal \
                     without guaranteed idempotent retry",
                ),
            });
        } else if contract.idempotency == Idempotency::DeterministicPure {
            errors.push(CompileError::IdempotencyViolation {
                action: contract.id,
                side_effect: contract.side_effect,
                reason: Box::from("side-effecting action declares Idempotency::DeterministicPure"),
            });
        } else {
            errors.push(CompileError::IdempotencyViolation {
                action: contract.id,
                side_effect: contract.side_effect,
                reason: Box::from(
                    "side-effecting action does not satisfy compile idempotency gate",
                ),
            });
        }
        i = match i.checked_add(1) {
            Some(next) => next,
            None => break,
        };
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CompileErrors(errors))
    }
}
