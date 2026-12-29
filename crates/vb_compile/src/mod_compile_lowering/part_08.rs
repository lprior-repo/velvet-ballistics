#![allow(unused_imports)]
use super::*;
use crate::expression::ParsedExpression;
use crate::expression_bytecode::compile_expr_to_bytecode_with_step_slots;
use crate::mod_compile_errors::{CompileError, CompileErrors, non_string_key_error};
use crate::mod_compile_validation::{
    reject_unsupported_for_each_fields, validate_canonical_compile_scope,
};
use saphyr::Yaml;
use std::collections::HashMap;
use vb_core::workflow::node;
use vb_core::{
    AccessorProgram, CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind,
    CompiledWorkflow, ConstIdx, ConstValue, ExprIdx, ExprProgram, InputSlotKind, ResourceContract,
    SlotBranch, SlotIdx, StepIdx, WorkflowDigest, WorkflowError, WorkflowParts,
};
#[path = "local_resource_contract.rs"]
mod local_resource_contract;

impl SlotCompiler {
    pub(super) fn materialize_numeric_literal(
        &mut self,
        text: &str,
    ) -> Result<Option<SlotIdx>, CompileError> {
        if !self.source_literals {
            return Ok(None);
        }
        let Ok(value) = text.parse::<i64>() else {
            return Ok(None);
        };
        let key = Box::<str>::from(text);
        if let Some(slot) = self.numeric_literals.get(&key) {
            return Ok(Some(*slot));
        }
        let slot = self.allocate_slot()?;
        let constant = self.push_constant(ConstValue::I64(value))?;
        let id = step_idx(self.nodes.len())?;
        let next = checked_step_offset(id, 1, "literal", "next")?;
        self.push_node(node(
            id,
            CompiledNodeKind::SetConst { value: constant },
            Some(slot),
            Some(next),
        ));
        self.record_slot(slot);
        self.numeric_literals.insert(key, slot);
        Ok(Some(slot))
    }

    pub(super) fn numeric_literal_slot(
        &self,
        text: &str,
        step: usize,
        field: &'static str,
    ) -> Result<SlotIdx, CompileError> {
        if !self.source_literals {
            return super::slot_from_text(text, step, field).map_err(|errors| {
                errors
                    .0
                    .into_iter()
                    .next()
                    .unwrap_or(CompileError::StepFieldShape {
                        step,
                        field,
                        expected: "integer string",
                    })
            });
        }
        // The layout already contains every initializer. Never insert a node mid-body.
        self.numeric_literals
            .get(text)
            .copied()
            .ok_or(CompileError::StepFieldShape {
                step,
                field,
                expected: "integer string or slot reference",
            })
    }
    pub fn intern(&mut self, text: &str) -> Result<vb_core::SymbolId, CompileError> {
        self.symbols
            .intern(text)
            .map_err(|error| CompileError::ExpressionLoweringUnsupported {
                feature: error.to_string().into(),
            })
    }

    #[must_use]
    pub fn new() -> Self {
        Self {
            symbols: crate::source_symbols::SourceSymbolTable::new(),
            ..Self::default()
        }
    }

    pub fn allocate_slot(&mut self) -> Result<SlotIdx, CompileError> {
        let index = self.slot_count()?;
        let count = index
            .checked_add(1)
            .ok_or(CompileError::SlotIndexOutOfRange {
                value: i64::from(index),
            })?;
        self.reserve_slots(count)?;
        Ok(SlotIdx::new(index))
    }

    pub fn reserve_slots(&mut self, count: u16) -> Result<(), CompileError> {
        if count == 0 {
            return Ok(());
        }
        let current = self.slot_count()?;
        if count > current {
            let last = count
                .checked_sub(1)
                .ok_or(CompileError::SlotIndexOutOfRange { value: 0 })?;
            self.record_slot(SlotIdx::new(last));
        }
        Ok(())
    }

    pub fn push_constant(&mut self, value: ConstValue) -> Result<ConstIdx, CompileError> {
        let index = u16::try_from(self.constants.len()).map_err(|_| {
            CompileError::Workflow(WorkflowError::ConstOutOfBounds {
                constant: ConstIdx::new(u16::MAX),
            })
        })?;
        self.constants.push(value);
        Ok(ConstIdx::new(index))
    }

    pub fn push_expression(&mut self, program: ExprProgram) -> Result<ExprIdx, CompileError> {
        let index = u16::try_from(self.expressions.len()).map_err(|_| {
            CompileError::ExpressionLoweringUnsupported {
                feature: "expression table overflow".into(),
            }
        })?;
        self.expressions.push(program);
        Ok(ExprIdx::new(index))
    }

    pub fn push_accessor(
        &mut self,
        program: AccessorProgram,
    ) -> Result<vb_core::AccessorIdx, CompileError> {
        let index = u16::try_from(self.accessors.len()).map_err(|_| {
            CompileError::ExpressionLoweringUnsupported {
                feature: "accessor table overflow".into(),
            }
        })?;
        self.accessors.push(program);
        Ok(vb_core::AccessorIdx::new(index))
    }

    pub fn compile_expression_with_step_slots(
        &mut self,
        expr: &ParsedExpression,
        step_slots: &[(Box<str>, SlotIdx)],
    ) -> Result<ExprIdx, CompileError> {
        let program = compile_expr_to_bytecode_with_step_slots(
            expr,
            &mut self.constants,
            &mut self.accessors,
            step_slots,
        )?;
        self.push_expression(program)
    }

    pub fn record_slot(&mut self, slot: SlotIdx) {
        let value = slot.as_usize();
        self.max_slot = Some(match self.max_slot {
            Some(current) => current.max(value),
            None => value,
        });
    }

    pub fn record_input_slot(
        &mut self,
        slot: SlotIdx,
        kind: InputSlotKind,
        constraint: CompiledInputConstraint,
    ) {
        self.input_slots.push(CompiledInputSlot {
            slot,
            kind,
            constraint,
        });
        self.input_slots.sort_unstable_by_key(|input| input.slot);
    }

    pub fn push_node(&mut self, node: CompiledNode) {
        local_resource_contract::include(&mut self.resource_contract, &node);
        self.nodes.push(node);
    }

    pub fn slot_count(&self) -> Result<u16, CompileError> {
        match self.max_slot {
            Some(value) => {
                let count = value
                    .checked_add(1)
                    .ok_or(CompileError::SlotIndexOutOfRange { value: i64::MAX })?;
                u16::try_from(count).map_err(|_| CompileError::SlotIndexOutOfRange {
                    value: i64::from(u16::MAX),
                })
            }
            None => Ok(0),
        }
    }

    pub fn build_parts(
        self,
        name: &str,
        digest: WorkflowDigest,
    ) -> Result<WorkflowParts, CompileError> {
        Ok(WorkflowParts {
            name: Box::from(name),
            digest,
            semantic_source_identity: None,
            source_metadata: None,
            slot_count: self.slot_count()?,
            symbols_count: 0,
            nodes: self.nodes.into_boxed_slice(),
            expressions: self.expressions.into_boxed_slice(),
            accessors: self.accessors.into_boxed_slice(),
            constants: self.constants.into_boxed_slice(),
            entry: StepIdx::new(0),
            resource_contract: self.resource_contract,
            step_names: Box::new([]),
            input_slots: self.input_slots.into_boxed_slice(),
        })
    }
}

pub(super) fn validate_branch_route(
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
) -> Result<(), CompileError> {
    if branches.is_empty() && otherwise.is_none() {
        Err(CompileError::Workflow(WorkflowError::EmptyBranchTable))
    } else {
        Ok(())
    }
}
