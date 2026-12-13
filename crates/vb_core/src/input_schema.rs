#![forbid(unsafe_code)]

use crate::workflow::{CompiledInputConstraint, InputSlotKind};
use serde::{Deserialize, Serialize};

pub const MAX_INPUT_SCHEMA_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledInputField {
    pub name: Box<str>,
    pub kind: InputSlotKind,
    pub constraint: CompiledInputConstraint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum InputDefaultValue {
    Null,
    Bool(bool),
    I64(i64),
    Text(Box<str>),
    List(Box<[InputDefaultValue]>),
    Object(Vec<(Box<str>, InputDefaultValue)>),
}

mod decode;
mod materialize;
#[cfg(test)]
mod mutation_cases_tests;
pub use materialize::materialize_input_default;
mod defaults;
pub(crate) use defaults::apply_root_schema_defaults;
pub use defaults::{apply_input_schema_defaults, default_value};
