#![forbid(unsafe_code)]

use thiserror::Error;
use vb_core::diagnostic::{HasSymbolicCode, SymbolicCode};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum YamlError {
    #[error("unsupported trigger: {trigger}")]
    UnsupportedTrigger { trigger: &'static str },

    #[error("unsupported YAML feature: {feature}")]
    UnsupportedFeature { feature: &'static str },

    #[error("duplicate key found: {key}")]
    DuplicateKey { key: Box<str> },

    #[error("duplicate key found: {key} at line {line}, column {column}")]
    DuplicateKeyAt {
        key: Box<str>,
        line: usize,
        column: usize,
    },

    #[error("merge key forbidden at line {line}, column {column}")]
    MergeKeyForbidden { line: usize, column: usize },

    #[error("unsupported encoding: UTF-16 (save the workflow as UTF-8)")]
    UnsupportedEncoding,

    #[error("anchor/alias/merge key rejected")]
    AnchorAliasMerge,

    #[error("custom tag rejected: {tag}")]
    CustomTag { tag: Box<str> },

    #[error("binary scalar rejected")]
    BinaryScalar,

    #[error("multiple documents rejected")]
    MultipleDocuments { count: usize },

    #[error("YAML 1.1 ambiguous scalar rejected: {scalar}")]
    AmbiguousScalar { scalar: Box<str> },

    #[error("non-canonical scalar {scalar} rejected: write {accepted}")]
    NonCanonicalScalar {
        scalar: Box<str>,
        accepted: Box<str>,
    },

    #[error("source too large: {size} bytes, max {max}")]
    SourceTooLarge { size: usize, max: usize },

    #[error("nesting too deep: {depth}, max {max}")]
    NestingTooDeep { depth: u16, max: u16 },

    #[error("node limit exceeded: {count}, max {max}")]
    NodeLimitExceeded { count: u32, max: u32 },

    #[error("scalar too long: {len} bytes, max {max}")]
    ScalarTooLong { len: usize, max: usize },

    #[error("sequence too long: {len}, max {max}")]
    SequenceTooLong { len: usize, max: usize },

    #[error("mapping too large: {count} entries, max {max}")]
    MappingTooLarge { count: usize, max: usize },

    #[error("unknown field: {field}")]
    UnknownField { field: Box<str> },

    #[error("empty source")]
    EmptySource,

    #[error("missing required field: {field}")]
    MissingField { field: &'static str },

    #[error("field shape error: {field} expected {expected}")]
    FieldShape {
        field: &'static str,
        expected: &'static str,
    },

    #[error("parse error at line {line}: {reason}")]
    ParseError { line: usize, reason: Box<str> },

    #[error("forbidden YAML feature: {detail}")]
    ForbiddenFeature { detail: &'static str },

    #[error("legacy primitive not supported: {primitive} (use {canonical} instead)")]
    LegacyPrimitive {
        primitive: &'static str,
        canonical: &'static str,
    },
}

impl YamlError {
    #[must_use]
    pub fn code(&self) -> SymbolicCode {
        let s: &'static str = match self {
            Self::DuplicateKey { .. } | Self::DuplicateKeyAt { .. } => "DUPLICATE_KEY",
            Self::ForbiddenFeature { .. }
            | Self::AnchorAliasMerge
            | Self::CustomTag { .. }
            | Self::BinaryScalar
            | Self::MergeKeyForbidden { .. }
            | Self::UnsupportedEncoding
            | Self::MultipleDocuments { .. }
            | Self::AmbiguousScalar { .. }
            | Self::NonCanonicalScalar { .. }
            | Self::UnsupportedFeature { .. }
            | Self::ParseError { .. }
            | Self::LegacyPrimitive { .. } => "FORBIDDEN_YAML_FEATURE",
            Self::UnsupportedTrigger { .. } => "UNSUPPORTED_TRIGGER",
            Self::SourceTooLarge { .. } => "PAYLOAD_TOO_LARGE",
            Self::NestingTooDeep { .. }
            | Self::NodeLimitExceeded { .. }
            | Self::ScalarTooLong { .. }
            | Self::SequenceTooLong { .. }
            | Self::MappingTooLarge { .. } => "LIMIT_EXCEEDED",
            Self::UnknownField { .. } => "UNKNOWN_TOP_LEVEL_FIELD",
            Self::EmptySource | Self::MissingField { .. } => "MISSING_REQUIRED_FIELD",
            Self::FieldShape { .. } => "TYPE_MISMATCH",
        };
        if let Some(code) = SymbolicCode::from_static(s) {
            return code;
        }
        SymbolicCode::INTERNAL_INVARIANT
    }
}

impl HasSymbolicCode for YamlError {
    fn symbolic_code(&self) -> SymbolicCode {
        let s: &'static str = match self {
            YamlError::DuplicateKey { .. } | YamlError::DuplicateKeyAt { .. } => "DUPLICATE_KEY",
            YamlError::ForbiddenFeature { .. }
            | YamlError::AnchorAliasMerge
            | YamlError::CustomTag { .. }
            | YamlError::BinaryScalar
            | YamlError::MergeKeyForbidden { .. }
            | YamlError::UnsupportedEncoding
            | YamlError::MultipleDocuments { .. }
            | YamlError::AmbiguousScalar { .. }
            | YamlError::NonCanonicalScalar { .. }
            | YamlError::ParseError { .. }
            | YamlError::UnsupportedFeature { .. }
            | YamlError::LegacyPrimitive { .. } => "FORBIDDEN_YAML_FEATURE",
            YamlError::SourceTooLarge { .. } => "PAYLOAD_TOO_LARGE",
            YamlError::NestingTooDeep { .. }
            | YamlError::NodeLimitExceeded { .. }
            | YamlError::ScalarTooLong { .. }
            | YamlError::SequenceTooLong { .. }
            | YamlError::MappingTooLarge { .. } => "LIMIT_EXCEEDED",
            YamlError::UnknownField { .. } => "UNKNOWN_TOP_LEVEL_FIELD",
            YamlError::EmptySource | YamlError::MissingField { .. } => "MISSING_REQUIRED_FIELD",
            YamlError::FieldShape { .. } => "TYPE_MISMATCH",
            YamlError::UnsupportedTrigger { .. } => "UNSUPPORTED_TRIGGER",
        };
        SymbolicCode::from_static(s).unwrap_or(SymbolicCode::INTERNAL_INVARIANT)
    }
}

impl YamlError {
    #[must_use]
    pub fn symbolic_code_name(&self) -> &'static str {
        self.symbolic_code().as_str()
    }
}

pub type YamlResult<T> = Result<T, YamlError>;
