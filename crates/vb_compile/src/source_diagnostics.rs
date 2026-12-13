#![forbid(unsafe_code)]

use crate::{CompileError, mod_compile_validation::WORKFLOW_VERSION};
use vb_yaml::YamlError;

mod locations;
mod messages;
use messages::{explanation_for_code, message_for_code};

#[cfg(test)]
mod tests;

const REQUIRED_VALUE: &str = "required";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticSpan {
    pub line_start: usize,
    pub column_start: usize,
    pub line_end: usize,
    pub column_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repair {
    pub kind: &'static str,
    pub path: String,
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDiagnostic {
    pub code: &'static str,
    pub path: String,
    pub span: DiagnosticSpan,
    pub message: String,
    pub repair: Repair,
    pub explanation: &'static str,
}

#[must_use]
pub fn diagnose(source: &[u8], errors: &[CompileError]) -> Vec<SourceDiagnostic> {
    if errors.is_empty() {
        return Vec::new();
    }
    let locations = locations::Locations::new(source);
    errors
        .iter()
        .map(|error| diagnose_error(&locations, error))
        .collect()
}

#[must_use]
pub fn diagnose_yaml(source: &[u8], error: &YamlError) -> SourceDiagnostic {
    let locations = locations::Locations::new(source);
    let (path, span) = locations.yaml(error);
    let code = error.code().as_str();
    let kind = match error {
        YamlError::ParseError { .. } | YamlError::EmptySource => "fix_structure",
        YamlError::LegacyPrimitive { .. } => "set_value",
        _ => repair_kind(code),
    };
    let message = match error {
        YamlError::ParseError { .. } => "Invalid YAML syntax",
        YamlError::UnsupportedEncoding => "Workflow source must be UTF-8",
        YamlError::EmptySource => "Empty workflow document",
        YamlError::AmbiguousScalar { .. } => "Quote the ambiguous YAML scalar",
        YamlError::LegacyPrimitive { .. } => "Use the canonical primitive name",
        _ => message_for_code(code),
    };
    SourceDiagnostic {
        code,
        span,
        message: message.into(),
        repair: build_repair(kind, &path, yaml_field(error), yaml_expected(error)),
        path,
        explanation: explanation_for_code(code),
    }
}

fn diagnose_error(locations: &locations::Locations, error: &CompileError) -> SourceDiagnostic {
    let (path, span) = locations.compile(error);
    let code = error.code().as_str();
    let (kind, message) = match error {
        CompileError::Parse(_)
        | CompileError::CanonicalYaml {
            category: "parse_error",
            ..
        } => ("fix_structure", "Invalid YAML syntax"),
        CompileError::EmptySource => ("fix_structure", "Empty workflow document"),
        CompileError::Utf8(_) => ("fix_structure", "Workflow source must be UTF-8"),
        CompileError::UnknownTriggerField { .. } => ("remove_field", "Unknown trigger field"),
        CompileError::MissingStepId { .. } => ("add_field", "Missing step identifier"),
        CompileError::StepFieldShape { .. } => ("set_value", "Invalid step field shape"),
        _ => (repair_kind(code), message_for_code(code)),
    };
    SourceDiagnostic {
        code,
        span,
        message: message.into(),
        repair: build_repair(kind, &path, compile_field(error), compile_expected(error)),
        path,
        explanation: explanation_for_code(code),
    }
}

fn build_repair(
    kind: &'static str,
    base: &str,
    field: Option<&'static str>,
    expected: Option<&str>,
) -> Repair {
    let path = match (kind, field) {
        ("add_field", Some(field)) => format!("{base}.{field}"),
        _ => base.to_string(),
    };
    let value = match kind {
        "add_field" => Some(REQUIRED_VALUE.to_string()),
        "set_value" => expected.map(str::to_owned),
        _ => None,
    };
    Repair { kind, path, value }
}

fn repair_kind(code: &'static str) -> &'static str {
    match code {
        "MISSING_REQUIRED_FIELD" | "MISSING_STEP_PRIMITIVE" | "IDEMPOTENCY_VIOLATION" => {
            "add_field"
        }
        "UNKNOWN_TOP_LEVEL_FIELD"
        | "UNKNOWN_INPUT_SCHEMA_FIELD"
        | "UNKNOWN_STEP_FIELD"
        | "UNSUPPORTED_TOP_LEVEL_DECLARATION"
        | "MULTIPLE_STEP_PRIMITIVES" => "remove_field",
        "FORBIDDEN_YAML_FEATURE" => "remove_feature",
        "DUPLICATE_KEY" | "DUPLICATE_ID" => "deduplicate",
        "PAYLOAD_TOO_LARGE" | "LIMIT_EXCEEDED" => "reduce_size",
        "INVALID_THEN_TARGET"
        | "UNKNOWN_REFERENCE"
        | "SECRET_NOT_DECLARED"
        | "DIRECT_RUNTIME_REFERENCE"
        | "UNSUPPORTED_ACCESSOR_REFERENCE"
        | "POSSIBLY_SKIPPED_REFERENCE"
        | "UNREACHABLE_STEP" => "fix_target",
        "INVALID_EXPRESSION" => "fix_expression",
        "INVALID_FINISH" | "INVALID_COMPILED_WORKFLOW" => "fix_structure",
        _ => "set_value",
    }
}

fn compile_expected(error: &CompileError) -> Option<&str> {
    match error {
        CompileError::TriggerShape { expected, .. }
        | CompileError::InvalidTriggerField { expected, .. }
        | CompileError::FieldShape { expected, .. }
        | CompileError::InvalidInputSchema { expected, .. }
        | CompileError::StepFieldShape { expected, .. }
        | CompileError::TypeMismatch { expected, .. } => Some(*expected),
        CompileError::InvalidVersion { .. } => Some(WORKFLOW_VERSION),
        _ => None,
    }
}

fn compile_field(error: &CompileError) -> Option<&'static str> {
    match error {
        CompileError::MissingField { field } | CompileError::MissingTriggerField { field, .. } => {
            Some(*field)
        }
        CompileError::MissingStepField { field, .. } => field.rsplit('.').next(),
        CompileError::MissingStepId { .. } => Some("id"),
        CompileError::IdempotencyViolation { .. } => Some("idempotency"),
        _ => None,
    }
}

fn yaml_expected(error: &YamlError) -> Option<&str> {
    match error {
        YamlError::FieldShape { expected, .. } => Some(*expected),
        YamlError::LegacyPrimitive { canonical, .. } => Some(*canonical),
        _ => None,
    }
}

fn yaml_field(error: &YamlError) -> Option<&'static str> {
    match error {
        YamlError::MissingField { field } => Some(*field),
        _ => None,
    }
}

impl DiagnosticSpan {
    fn point(line: usize, column: usize) -> Self {
        Self {
            line_start: line.max(1),
            column_start: column.max(1),
            line_end: line.max(1),
            column_end: column.max(1),
        }
    }

    fn token(span: saphyr_parser::Span) -> Self {
        let mut point = Self::point(span.start.line(), span.start.col().saturating_add(1));
        point.extend(span);
        point
    }

    fn extend(&mut self, span: saphyr_parser::Span) {
        let end = (span.end.line(), span.end.col());
        if end.1 != 0 && end >= (self.line_start, self.column_start) {
            (self.line_end, self.column_end) = end;
        }
    }
}
