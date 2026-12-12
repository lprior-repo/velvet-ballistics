#![forbid(unsafe_code)]

use super::{ExampleAst, InputField, ResultMapping, SecretField, StepAst, TriggerAst, VarField};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowSource {
    pub(crate) version: String,
    pub(crate) name: String,
    pub(crate) trigger: TriggerAst,
    pub(crate) inputs: Vec<InputField>,
    pub(crate) vars: Vec<VarField>,
    pub(crate) secrets: Vec<SecretField>,
    pub(crate) steps: Vec<StepAst>,
    pub(crate) result: Option<ResultMapping>,
    pub(crate) examples: Vec<ExampleAst>,
}

impl WorkflowSource {
    #[doc(hidden)]
    pub fn new(parts: WorkflowSourceParts) -> Self {
        Self::from_parts(parts)
    }

    fn from_parts(parts: WorkflowSourceParts) -> Self {
        Self {
            version: parts.version,
            name: parts.name,
            trigger: parts.trigger,
            inputs: parts.inputs,
            vars: parts.vars,
            secrets: parts.secrets,
            steps: parts.steps,
            result: parts.result,
            examples: parts.examples,
        }
    }

    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn trigger(&self) -> &TriggerAst {
        &self.trigger
    }

    #[must_use]
    pub fn inputs(&self) -> &[InputField] {
        &self.inputs
    }

    #[must_use]
    pub fn vars(&self) -> &[VarField] {
        &self.vars
    }

    #[must_use]
    pub fn secrets(&self) -> &[SecretField] {
        &self.secrets
    }

    #[must_use]
    pub fn steps(&self) -> &[StepAst] {
        &self.steps
    }

    #[must_use]
    pub fn result(&self) -> Option<&ResultMapping> {
        self.result.as_ref()
    }

    #[must_use]
    pub fn examples(&self) -> &[ExampleAst] {
        &self.examples
    }
}

#[doc(hidden)]
pub struct WorkflowSourceParts {
    pub version: String,
    pub name: String,
    pub trigger: TriggerAst,
    pub inputs: Vec<InputField>,
    pub vars: Vec<VarField>,
    pub secrets: Vec<SecretField>,
    pub steps: Vec<StepAst>,
    pub result: Option<ResultMapping>,
    pub examples: Vec<ExampleAst>,
}
