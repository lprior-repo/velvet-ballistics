//! Shared source-aware diagnostic formatting for CLI failure surfaces.
//!
//! Cold path only: formats the [`SourceDiagnostic`] values produced by
//! `vb_compile::source_diagnostics` for the `validate`, `compile`, `run`, and
//! `verify` workflow failure surfaces. Success paths never enter this module.
//!
//! Routing and envelope discipline are unchanged: structured modes keep the
//! standard failure envelope (`success`, `error`, `exit_code`, `message`) on
//! stderr and add an additive `diagnostics` array only when diagnostics are
//! present; text mode keeps the existing error labels and appends labeled
//! diagnostic blocks to stderr. Rendered text is bounded and never echoes raw
//! workflow source, so secret values cannot leak through a diagnostic.
#![forbid(unsafe_code)]

use crate::args::OutputFormat;
use crate::exit_code::CliExitCode;
use crate::output::{json_error, write_stderr_line};
use vb_compile::source_diagnostics::SourceDiagnostic;

/// Maximum characters rendered from a diagnostic message, path, or repair
/// value before the truncation marker. Mirrors the bound already applied by
/// `crate::validate::compile_errors_message`.
const MAX_RENDERED_CHARS: usize = 240;

/// Marker appended when a rendered value exceeds [`MAX_RENDERED_CHARS`].
const TRUNCATION_MARKER: &str = "...";

/// Writes a workflow failure with source-aware diagnostics.
///
/// Text mode writes `message` to stderr, then one labeled block per
/// diagnostic. Structured modes write the standard failure envelope and add a
/// `diagnostics` array when diagnostics are present, preserving the existing
/// envelope fields, exit code, and stderr routing.
pub(crate) fn write_workflow_failure(
    message: &str,
    diagnostics: &[SourceDiagnostic],
    output: OutputFormat,
    code: CliExitCode,
) {
    if output == OutputFormat::Text {
        write_stderr_line(format_args!("{message}"));
        write_diagnostic_blocks(diagnostics);
        return;
    }

    let mut envelope = serde_json::Map::new();
    envelope.insert("success".to_string(), serde_json::Value::Bool(false));
    envelope.insert(
        "error".to_string(),
        serde_json::Value::String(format!("{code:?}")),
    );
    envelope.insert(
        "exit_code".to_string(),
        serde_json::Value::from(u8::from(code)),
    );
    envelope.insert(
        "message".to_string(),
        serde_json::Value::String(message.to_string()),
    );
    if !diagnostics.is_empty() {
        envelope.insert("diagnostics".to_string(), diagnostics_json(diagnostics));
    }
    json_error(&serde_json::Value::Object(envelope), output);
}

/// Reports compile errors on a workflow failure surface.
///
/// Preserves the existing text-mode `compile error:` labels and the
/// structured failure envelope, and adds source-aware diagnostics in both
/// modes. Shared by the `compile` and `run` failure surfaces.
pub(crate) fn report_compile_errors(
    source: &[u8],
    errors: &[vb_compile::CompileError],
    output: OutputFormat,
    code: CliExitCode,
) {
    let diagnostics = vb_compile::source_diagnostics::diagnose(source, errors);
    if output == OutputFormat::Text {
        for err in errors {
            write_stderr_line(format_args!("compile error: {err}"));
        }
        write_diagnostic_blocks(&diagnostics);
    } else {
        write_workflow_failure(
            &crate::validate::compile_errors_message(errors),
            &diagnostics,
            output,
            code,
        );
    }
}

/// Writes text-mode diagnostic blocks to stderr, three lines per diagnostic.
pub(crate) fn write_diagnostic_blocks(diagnostics: &[SourceDiagnostic]) {
    for diagnostic in diagnostics {
        let span = diagnostic.span;
        write_stderr_line(format_args!(
            "source diagnostic: {} at {} ({}:{}-{}:{}): {}",
            diagnostic.code,
            bounded_text(&diagnostic.path),
            span.line_start,
            span.column_start,
            span.line_end,
            span.column_end,
            bounded_text(&diagnostic.message),
        ));
        write_stderr_line(format_args!(
            "  repair: {} at {}{}",
            diagnostic.repair.kind,
            bounded_text(&diagnostic.repair.path),
            repair_value_suffix(diagnostic.repair.value.as_deref()),
        ));
        write_stderr_line(format_args!(
            "  explanation: {}",
            diagnostic.explanation
        ));
    }
}

/// Builds the JSON array value for the additive `diagnostics` envelope field.
fn diagnostics_json(diagnostics: &[SourceDiagnostic]) -> serde_json::Value {
    let items = diagnostics
        .iter()
        .map(|diagnostic| {
            let span = diagnostic.span;
            serde_json::json!({
                "code": diagnostic.code,
                "path": bounded_text(&diagnostic.path),
                "span": {
                    "line_start": span.line_start,
                    "column_start": span.column_start,
                    "line_end": span.line_end,
                    "column_end": span.column_end,
                },
                "message": bounded_text(&diagnostic.message),
                "repair": {
                    "kind": diagnostic.repair.kind,
                    "path": bounded_text(&diagnostic.repair.path),
                    "value": diagnostic.repair.value.as_deref().map(bounded_text),
                },
                "explanation": diagnostic.explanation,
            })
        })
        .collect::<Vec<_>>();
    serde_json::Value::Array(items)
}

/// Renders the optional repair value hint as ` = value`.
fn repair_value_suffix(value: Option<&str>) -> String {
    match value {
        Some(value) => format!(" = {}", bounded_text(value)),
        None => String::new(),
    }
}

/// Bounds a rendered string to [`MAX_RENDERED_CHARS`] characters, appending
/// [`TRUNCATION_MARKER`] when longer. Character-based, so multi-byte
/// characters stay intact and no string slicing occurs.
fn bounded_text(value: &str) -> String {
    if value.chars().count() <= MAX_RENDERED_CHARS {
        return value.to_string();
    }
    let head: String = value.chars().take(MAX_RENDERED_CHARS).collect();
    format!("{head}{TRUNCATION_MARKER}")
}