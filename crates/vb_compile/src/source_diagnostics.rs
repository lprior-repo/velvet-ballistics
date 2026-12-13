//! Source-aware diagnostics for the cold YAML compilation path.
//!
//! [`diagnose`] and [`diagnose_yaml`] convert compile and YAML errors into
//! [`SourceDiagnostic`] values carrying a stable symbolic code, a JSON-path
//! location rooted at `$`, a 1-based inclusive [`DiagnosticSpan`], a bounded
//! message, a deterministic typed [`Repair`] hint, and a static explanation.
//!
//! Source positions are delegated to the `locations` submodule. Messages are
//! built from the error's own canonical text and never echo the raw source,
//! so secret values in the workflow never leak through a diagnostic. Repair
//! kinds: `add_field`, `set_value`, `remove_field`, `remove_feature`,
//! `deduplicate`, `reduce_size`, `fix_target`, `fix_expression`,
//! `fix_structure`.

#![forbid(unsafe_code)]

use crate::{CompileError, mod_compile_validation::WORKFLOW_VERSION};
use vb_yaml::YamlError;

mod locations;

/// Maximum byte length of a diagnostic message, truncation marker included.
pub const MAX_MESSAGE_BYTES: usize = 512;

/// Byte length of the truncation marker (`U+2026 HORIZONTAL ELLIPSIS`).
const ELLIPSIS_BYTES: usize = 3;

/// Value hint carried by repairs that add a missing required field.
const REQUIRED_VALUE: &str = "required";

/// Fallback explanation for codes without a dedicated entry.
const EXPLANATION_DEFAULT: &str =
    "Repair the workflow at the reported path so the compiler accepts it.";

/// A 1-based inclusive source span for one diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagnosticSpan {
    /// First line of the span.
    pub line_start: usize,
    /// First column of the span.
    pub column_start: usize,
    /// Last line of the span.
    pub line_end: usize,
    /// Last column of the span.
    pub column_end: usize,
}

/// A deterministic, typed repair hint for one diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repair {
    /// Repair operation name (taxonomy in the module docs).
    pub kind: &'static str,
    /// JSON path rooted at `$` where the repair applies.
    pub path: String,
    /// Expected value when the repair kind carries one.
    pub value: Option<String>,
}

/// One source-aware diagnostic for a compile or YAML error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDiagnostic {
    /// Stable symbolic code, identical to the error's `code().as_str()`.
    pub code: &'static str,
    /// JSON path rooted at `$` where the error was detected.
    pub path: String,
    /// 1-based inclusive source span of the error.
    pub span: DiagnosticSpan,
    /// Bounded human-readable message; never echoes raw source.
    pub message: String,
    /// Deterministic repair hint for this diagnostic.
    pub repair: Repair,
    /// Static explanation of why the error matters.
    pub explanation: &'static str,
}

/// Diagnoses every compile error against the workflow source.
///
/// Returns one [`SourceDiagnostic`] per error, in input order.
#[must_use]
pub fn diagnose(source: &[u8], errors: &[CompileError]) -> Vec<SourceDiagnostic> {
    errors.iter().map(|error| diagnose_error(source, error)).collect()
}

/// Diagnoses one YAML profile or parse error against the workflow source.
#[must_use]
pub fn diagnose_yaml(source: &[u8], error: &YamlError) -> SourceDiagnostic {
    let (path, span) = locations::locate_yaml(source, error);
    let code = error.code().as_str();
    SourceDiagnostic {
        code,
        path: path.clone(),
        span,
        message: bounded_message(&error.to_string()),
        repair: build_repair(
            repair_kind(code),
            &path,
            yaml_field(error),
            repair_value(code, yaml_expected(error)),
        ),
        explanation: explanation_for_code(code),
    }
}

/// Diagnoses one compile error against the workflow source.
fn diagnose_error(source: &[u8], error: &CompileError) -> SourceDiagnostic {
    let (path, span) = locations::locate(source, error);
    let code = error.code().as_str();
    SourceDiagnostic {
        code,
        path: path.clone(),
        span,
        message: bounded_message(&error.to_string()),
        repair: build_repair(
            repair_kind(code),
            &path,
            compile_field(error),
            repair_value(code, compile_expected(error)),
        ),
        explanation: explanation_for_code(code),
    }
}

/// Builds the typed repair for one diagnostic.
fn build_repair(
    kind: &'static str,
    base: &str,
    field: Option<&'static str>,
    value: Option<String>,
) -> Repair {
    let path = match (kind, field) {
        ("add_field", Some(field)) => append_field(base, field),
        _ => base.to_string(),
    };
    Repair { kind, path, value }
}

/// Appends a field name to a JSON path.
fn append_field(base: &str, field: &str) -> String {
    match base {
        "$" => format!("$.{field}"),
        other => format!("{other}.{field}"),
    }
}

/// Maps a diagnostic code to its deterministic repair kind.
fn repair_kind(code: &'static str) -> &'static str {
    match code {
        "MISSING_REQUIRED_FIELD" | "MISSING_STEP_PRIMITIVE" | "IDEMPOTENCY_VIOLATION" => {
            "add_field"
        }
        "UNKNOWN_TOP_LEVEL_FIELD" | "UNKNOWN_INPUT_SCHEMA_FIELD" | "UNKNOWN_STEP_FIELD"
        | "UNSUPPORTED_TOP_LEVEL_DECLARATION" | "MULTIPLE_STEP_PRIMITIVES" => "remove_field",
        "FORBIDDEN_YAML_FEATURE" => "remove_feature",
        "DUPLICATE_KEY" | "DUPLICATE_ID" => "deduplicate",
        "PAYLOAD_TOO_LARGE" | "LIMIT_EXCEEDED" => "reduce_size",
        "INVALID_THEN_TARGET" | "UNKNOWN_REFERENCE" | "SECRET_NOT_DECLARED"
        | "DIRECT_RUNTIME_REFERENCE" | "UNSUPPORTED_ACCESSOR_REFERENCE"
        | "POSSIBLY_SKIPPED_REFERENCE" | "UNREACHABLE_STEP" => "fix_target",
        "INVALID_EXPRESSION" => "fix_expression",
        "INVALID_FINISH" | "INVALID_COMPILED_WORKFLOW" => "fix_structure",
        _ => "set_value",
    }
}

/// Builds the repair value hint for one code.
fn repair_value(code: &'static str, expected: Option<&str>) -> Option<String> {
    match (repair_kind(code), expected) {
        ("add_field", _) => Some(REQUIRED_VALUE.to_string()),
        ("set_value", Some(text)) => Some(text.to_string()),
        _ => None,
    }
}

/// Expected-value hints carried by compile errors.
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

/// Field names carried by compile errors that add a required field.
fn compile_field(error: &CompileError) -> Option<&'static str> {
    match error {
        CompileError::MissingField { field }
        | CompileError::MissingStepField { field, .. }
        | CompileError::MissingTriggerField { field, .. } => Some(*field),
        CompileError::IdempotencyViolation { .. } => Some("idempotency"),
        _ => None,
    }
}

/// Expected-value hints carried by YAML errors.
fn yaml_expected(error: &YamlError) -> Option<&str> {
    match error {
        YamlError::FieldShape { expected, .. } => Some(*expected),
        YamlError::LegacyPrimitive { canonical, .. } => Some(*canonical),
        _ => None,
    }
}

/// Field names carried by YAML errors that add a required field.
fn yaml_field(error: &YamlError) -> Option<&'static str> {
    match error {
        YamlError::MissingField { field } => Some(*field),
        _ => None,
    }
}

/// Truncates a message on a UTF-8 boundary within `MAX_MESSAGE_BYTES`.
fn bounded_message(text: &str) -> String {
    let head_budget = MAX_MESSAGE_BYTES.saturating_sub(ELLIPSIS_BYTES);
    let mut head = String::new();
    let mut truncated = false;
    for ch in text.chars() {
        match head.len().checked_add(ch.len_utf8()) {
            Some(next) if next <= head_budget => head.push(ch),
            _ => truncated = true,
        }
    }
    if truncated {
        head.push('…');
    }
    head
}

/// Static explanation per diagnostic code.
fn explanation_for_code(code: &'static str) -> &'static str {
    match code {
        "MISSING_REQUIRED_FIELD" => {
            "A required field is missing; add it at the reported path and recompile."
        }
        "MISSING_STEP_PRIMITIVE" => {
            "The step declares no primitive; add exactly one primitive field such as set, do, wait, or finish."
        }
        "IDEMPOTENCY_VIOLATION" => {
            "The action may be retried after crash recovery, so it needs a durable idempotency field."
        }
        "TYPE_MISMATCH" => {
            "A value has the wrong type or shape; replace it with the expected form in the repair value."
        }
        "UNSUPPORTED_TRIGGER" => "The trigger kind is not supported; use a trigger kind the engine accepts.",
        "INVALID_VERSION" => "The version must be the canonical workflow version; set the repair value.",
        "INVALID_ID" | "RESERVED_ID" => {
            "The name is not a valid Velvet v1 name; choose an identifier that satisfies the naming rules."
        }
        "DUPLICATE_KEY" => "The mapping key appears more than once; keep exactly one entry for this key.",
        "DUPLICATE_ID" => "An identifier is used more than once; keep exactly one definition.",
        "UNKNOWN_TOP_LEVEL_FIELD" | "UNKNOWN_INPUT_SCHEMA_FIELD" | "UNKNOWN_STEP_FIELD" => {
            "The field is unknown; remove it or rename it to a supported field."
        }
        "UNSUPPORTED_TOP_LEVEL_DECLARATION" => {
            "The top-level declaration is not supported by the canonical compiler handoff; remove it."
        }
        "MULTIPLE_STEP_PRIMITIVES" => "The step declares more than one primitive; keep exactly one.",
        "FORBIDDEN_YAML_FEATURE" => {
            "The strict YAML profile forbids this construct; remove the anchor, alias, tag, merge key, or ambiguous scalar."
        }
        "PAYLOAD_TOO_LARGE" | "LIMIT_EXCEEDED" => {
            "A bounded resource limit is exceeded; reduce the corresponding size or count."
        }
        "INVALID_THEN_TARGET" => "A control-flow target does not resolve; point it at a declared forward step.",
        "UNKNOWN_REFERENCE" | "SECRET_NOT_DECLARED" => {
            "The reference does not resolve to a declared name; declare it or fix the reference."
        }
        "DIRECT_RUNTIME_REFERENCE" => {
            "The reference reaches runtime state directly; route it through a declared step output."
        }
        "UNSUPPORTED_ACCESSOR_REFERENCE" => "The accessor path is not supported; use a supported accessor shape.",
        "POSSIBLY_SKIPPED_REFERENCE" => {
            "The referenced output may be skipped on some paths; guard the consumer or restructure."
        }
        "UNREACHABLE_STEP" => "The step is unreachable from the workflow entry; restructure control flow so it can run.",
        "UNKNOWN_OUTPUT_NAME" => {
            "The finish result references an output that was never declared; reference a declared output name."
        }
        "SECRET_RESULT_LEAK" => "A secret-tainted value reaches a public result field; use a non-secret value there.",
        "CONST_OUT_OF_BOUNDS" => "A constant index is outside the compiled constant pool; correct the constant reference.",
        "INVALID_EXPRESSION" => "An expression failed to lex, parse, or lower; correct the expression at the reported path.",
        "INVALID_FINISH" => "The workflow finish shape is invalid; make the last step a canonical finish.",
        "INVALID_FOR_EACH" | "INVALID_TOGETHER" | "INVALID_COLLECT" | "INVALID_REDUCE"
        | "INVALID_REPEAT" | "INVALID_WAIT" | "INVALID_ASK" | "INVALID_RETRY"
        | "INVALID_ON_ERROR" | "INVALID_CHOOSE" => {
            "Primitive fields do not match the canonical shape for this primitive; correct the fields named in the repair."
        }
        "INVALID_COMPILED_WORKFLOW" => {
            "The compiled workflow IR failed validation; restructure the workflow so the IR is well-formed."
        }
        _ => EXPLANATION_DEFAULT,
    }
}
