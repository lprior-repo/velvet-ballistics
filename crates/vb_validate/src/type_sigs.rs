#![forbid(unsafe_code)]
#![allow(unreachable_pub)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValueType {
    Null,
    Boolean,
    Number,
    Text,
    Object,
    List,
    Any,
}

impl ValueType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Boolean => "boolean",
            Self::Number => "number",
            Self::Text => "text",
            Self::Object => "object",
            Self::List => "list",
            Self::Any => "any",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Taint {
    Clean,
    Secret,
}

impl Taint {
    pub fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Secret, _) | (_, Self::Secret) => Self::Secret,
            (Self::Clean, Self::Clean) => Self::Clean,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueFact {
    pub value_type: ValueType,
    pub taint: Taint,
}

impl ValueFact {
    pub const fn clean(value_type: ValueType) -> Self {
        Self {
            value_type,
            taint: Taint::Clean,
        }
    }

    pub const fn secret(value_type: ValueType) -> Self {
        Self {
            value_type,
            taint: Taint::Secret,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InputDecl {
    pub name: String,
    pub schema_type: ValueType,
    pub is_secret: bool,
}

#[derive(Debug, Clone)]
pub struct ResourceLimits {
    pub max_steps: usize,
    pub max_slots: usize,
    pub max_constants: usize,
    pub max_accessors: usize,
    pub max_expressions: usize,
    pub max_expr_stack: usize,
    pub max_step_budget_per_tick: usize,
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_blob_bytes: usize,
    pub max_ipc_payload_bytes: usize,
    pub max_retry_attempts: usize,
    pub max_fanout: usize,
    pub max_collect_items: usize,
    pub max_queue_depth: usize,
    pub max_journal_batch_bytes: usize,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_steps: 1_000,
            max_slots: 65_535,
            max_constants: 8_192,
            max_accessors: 8_192,
            max_expressions: 4_096,
            max_expr_stack: 64,
            max_step_budget_per_tick: 10_000,
            max_input_bytes: 1_048_576,
            max_output_bytes: 1_048_576,
            max_blob_bytes: 16_777_216,
            max_ipc_payload_bytes: 1_048_576,
            max_retry_attempts: 10,
            max_fanout: 256,
            max_collect_items: 1_000,
            max_queue_depth: 1_024,
            max_journal_batch_bytes: 1_048_576,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorkflowTypes {
    pub inputs: Vec<InputDecl>,
    pub vars: Vec<(String, ValueType)>,
    pub secrets: Vec<String>,
    pub steps: Vec<StepTypes>,
    pub resource_contract: ResourceLimits,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct StepTypes {
    pub id: String,
    pub kind: StepKind,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum StepKind {
    Save { value: TypedValue },
    Choose { condition: TypedValue },
    Finish { result: TypedValue },
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum TypedValue {
    Literal(ValueType),
    Reference(String),
    Slot(usize),
    Composite(Vec<TypedValue>),
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::{ResourceLimits, StepKind, StepTypes, TypedValue, WorkflowTypes};

    pub(crate) fn make_workflow(steps: Vec<StepTypes>) -> WorkflowTypes {
        WorkflowTypes {
            inputs: vec![],
            vars: vec![],
            secrets: vec![],
            steps,
            resource_contract: ResourceLimits::default(),
        }
    }

    pub(crate) fn save_step(id: &str, value: TypedValue) -> StepTypes {
        StepTypes {
            id: id.to_owned(),
            kind: StepKind::Save { value },
        }
    }

    pub(crate) fn choose_step(id: &str, condition: TypedValue) -> StepTypes {
        StepTypes {
            id: id.to_owned(),
            kind: StepKind::Choose { condition },
        }
    }

    pub(crate) fn finish_step(id: &str, result: TypedValue) -> StepTypes {
        StepTypes {
            id: id.to_owned(),
            kind: StepKind::Finish { result },
        }
    }
}

#[cfg(test)]
#[path = "type_sigs/tests.rs"]
mod tests;
