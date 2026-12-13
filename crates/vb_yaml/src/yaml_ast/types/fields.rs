#![forbid(unsafe_code)]

use super::{AuthorEntry, AuthorValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputField {
    pub key: String,
    pub value: AuthorValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarField {
    pub key: String,
    pub value: AuthorValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretField {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultMapping {
    pub fields: Vec<AuthorEntry<AuthorValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExampleAst {
    pub description: Option<String>,
    pub input: Option<AuthorValue>,
    pub expected: Option<AuthorValue>,
}
