#![forbid(unsafe_code)]

use crate::span::Span;
use serde::{Deserialize, Serialize};
use thiserror::Error;

mod codec;
mod registry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CodeCategory {
    Schema,
    Reference,
    ControlFlow,
    TypeTaint,
    Gate,
    ContractDiscovery,
    Compilation,
    WorkflowIr,
    Expression,
    Accessor,
    Lowering,
    Storage,
    Runtime,
    Ipc,
    Lifecycle,
    RuntimeBoundary,
    Internal,
}

impl CodeCategory {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CodeCategory::Schema => "SCHEMA",
            CodeCategory::Reference => "REFERENCE",
            CodeCategory::ControlFlow => "CONTROL_FLOW",
            CodeCategory::TypeTaint => "TYPE_TAINT",
            CodeCategory::Gate => "GATE",
            CodeCategory::ContractDiscovery => "CONTRACT_DISCOVERY",
            CodeCategory::Compilation => "COMPILATION",
            CodeCategory::WorkflowIr => "WORKFLOW_IR",
            CodeCategory::Expression => "EXPRESSION",
            CodeCategory::Accessor => "ACCESSOR",
            CodeCategory::Lowering => "LOWERING",
            CodeCategory::Storage => "STORAGE",
            CodeCategory::Runtime => "RUNTIME",
            CodeCategory::Ipc => "IPC",
            CodeCategory::Lifecycle => "LIFECYCLE",
            CodeCategory::RuntimeBoundary => "RUNTIME_BOUNDARY",
            CodeCategory::Internal => "INTERNAL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeEntry {
    pub symbolic: &'static str,
    pub numeric: u16,
    pub category: CodeCategory,
    pub deprecated: bool,
}

pub const CODE_REGISTRY: &[CodeEntry] = registry::ENTRIES;

#[must_use]
pub fn symbolic_to_numeric(symbolic: &str) -> Option<u16> {
    for entry in CODE_REGISTRY {
        if entry.symbolic == symbolic {
            return Some(entry.numeric);
        }
    }
    None
}

#[must_use]
pub fn numeric_to_symbolic(numeric: u16) -> Option<&'static str> {
    for entry in CODE_REGISTRY {
        if entry.numeric == numeric {
            return Some(entry.symbolic);
        }
    }
    None
}

#[must_use]
pub fn numeric_to_symbolic_code(numeric: u16) -> Option<SymbolicCode> {
    numeric_to_symbolic(numeric).map(SymbolicCode)
}

#[must_use]
pub fn is_registered_symbolic(name: &str) -> bool {
    symbolic_to_numeric(name).is_some()
}

#[must_use]
pub fn is_registered_numeric(code: u16) -> bool {
    numeric_to_symbolic(code).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct SymbolicCode(&'static str);

impl SymbolicCode {
    pub const INTERNAL_INVARIANT: Self = Self("INTERNAL_INVARIANT_VIOLATION");
    pub const MISSING_REQUIRED_FIELD: Self = Self("MISSING_REQUIRED_FIELD");

    #[must_use]
    pub fn from_static(s: &'static str) -> Option<Self> {
        if is_registered_symbolic(s) {
            Some(Self(s))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    #[must_use]
    pub fn numeric_code(self) -> Option<u16> {
        symbolic_to_numeric(self.0)
    }

    #[must_use]
    pub fn as_diagnostic_code(self) -> Option<DiagnosticCode> {
        self.numeric_code().map(DiagnosticCode::new)
    }

    #[must_use]
    pub fn category(self) -> Option<CodeCategory> {
        self.numeric_code().map(category_from_numeric)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
#[error("unknown symbolic diagnostic code: {name}")]
pub struct SymbolicCodeParseError {
    pub name: Box<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct DiagnosticCode(u16);

impl DiagnosticCode {
    #[must_use]
    pub const fn new(code: u16) -> Self {
        Self(code)
    }

    #[must_use]
    pub const fn code(self) -> u16 {
        self.0
    }

    #[must_use]
    pub fn symbolic_code(self) -> Option<SymbolicCode> {
        numeric_to_symbolic(self.0).map(SymbolicCode)
    }

    #[must_use]
    pub fn category(self) -> Option<CodeCategory> {
        if !is_supported_code(self.0) {
            return None;
        }
        Some(category_from_numeric(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DiagnosticCodeParseError {
    #[error("diagnostic code must use format E0101")]
    InvalidFormat,
    #[error("diagnostic code is outside the supported ranges")]
    UnsupportedCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: SymbolicCode,
    pub numeric_code: DiagnosticCode,
    pub message: Box<str>,
    pub severity: Severity,
    pub span: Span,
    pub source_file: Option<Box<str>>,
}

impl Diagnostic {
    #[must_use]
    pub fn new(
        code: SymbolicCode,
        message: Box<str>,
        severity: Severity,
        span: Span,
        source_file: Option<Box<str>>,
    ) -> Self {
        let numeric_code = match code.as_diagnostic_code() {
            Some(nc) => nc,
            None => DiagnosticCode::new(0x1309),
        };
        Self {
            code,
            numeric_code,
            message,
            severity,
            source_file,
            span,
        }
    }

    #[must_use]
    pub fn from_numeric(
        code: DiagnosticCode,
        message: Box<str>,
        severity: Severity,
        span: Span,
        source_file: Option<Box<str>>,
    ) -> Option<Self> {
        let symbolic = code.symbolic_code()?;
        Some(Self {
            code: symbolic,
            numeric_code: code,
            message,
            severity,
            source_file,
            span,
        })
    }
}

pub trait HasSymbolicCode {
    #[must_use]
    fn symbolic_code(&self) -> SymbolicCode;
}

#[must_use]
pub fn category_from_numeric(numeric: u16) -> CodeCategory {
    for entry in CODE_REGISTRY {
        if entry.numeric == numeric {
            return entry.category;
        }
    }
    category_from_prefix(numeric)
}

fn category_from_prefix(numeric: u16) -> CodeCategory {
    let [high_byte, _] = numeric.to_be_bytes();
    match high_byte {
        0x01 => CodeCategory::Schema,
        0x02 => CodeCategory::Reference,
        0x03 => CodeCategory::ControlFlow,
        0x04 => CodeCategory::TypeTaint,
        0x05 => CodeCategory::Gate,
        0x06 => CodeCategory::ContractDiscovery,
        0x10 => CodeCategory::Compilation,
        0x11 => CodeCategory::WorkflowIr,
        0x12 => CodeCategory::Expression,
        0x13 => CodeCategory::Accessor,
        0x14 => CodeCategory::Lowering,
        0x15 => CodeCategory::Lifecycle,
        0x20 => CodeCategory::Storage,
        0x30 => CodeCategory::Runtime,
        0x32 => CodeCategory::Ipc,
        0x33 => CodeCategory::Lifecycle,
        0x40 | 0x41 | 0x50 => CodeCategory::RuntimeBoundary,
        _ => CodeCategory::Internal,
    }
}

#[must_use]
pub(crate) fn is_supported_code(code: u16) -> bool {
    is_registered_numeric(code)
}

#[cfg(test)]
#[path = "diagnostic/tests_and_verification.rs"]
mod tests_and_verification;
