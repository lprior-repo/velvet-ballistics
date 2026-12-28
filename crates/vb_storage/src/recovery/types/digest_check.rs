#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DigestCheck {
    WorkflowSourceOnly,
    WorkflowAndIr,
    Full,
}
