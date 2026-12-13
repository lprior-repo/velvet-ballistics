#![forbid(unsafe_code)]

pub(crate) mod parse;
pub(crate) mod parse_fields;
mod parse_helpers;
pub(crate) mod parse_steps;
pub(crate) mod parse_trigger;
pub mod types;

pub use types::{
    AuthorEntry, AuthorValue, ChooseBranch, ErrorHandlerAst, ExampleAst, InputField, ResultMapping,
    RetryPolicy, ScalarValue, SecretField, StepAst, StepPrimitive, TogetherBranch, TriggerAst,
    VarField, WorkflowSource,
};

#[cfg(any(test, feature = "test-util"))]
pub use types::WorkflowSourceParts;

pub(crate) use parse::parse_workflow_ast;
