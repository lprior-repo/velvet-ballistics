#![forbid(unsafe_code)]

use crate::args::OutputFormat;
use crate::exit_code::CliExitCode;
use crate::output::{json_error, write_stderr_line};
use vb_compile::source_diagnostics::SourceDiagnostic;

const MAX_RENDERED_CHARS: usize = 240;

const TRUNCATION_MARKER: &str = "...";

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
        write_stderr_line(format_args!("  explanation: {}", diagnostic.explanation));
    }
}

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

fn repair_value_suffix(value: Option<&str>) -> String {
    match value {
        Some(value) => format!(" = {}", bounded_text(value)),
        None => String::new(),
    }
}

fn bounded_text(value: &str) -> std::borrow::Cow<'_, str> {
    if value.chars().nth(MAX_RENDERED_CHARS).is_none() {
        return std::borrow::Cow::Borrowed(value);
    }
    let prefix_chars = MAX_RENDERED_CHARS.saturating_sub(TRUNCATION_MARKER.len());
    let mut head: String = value.chars().take(prefix_chars).collect();
    head.push_str(TRUNCATION_MARKER);
    std::borrow::Cow::Owned(head)
}

#[cfg(test)]
mod tests {
    use super::{MAX_RENDERED_CHARS, TRUNCATION_MARKER, bounded_text};

    #[test]
    fn rendered_diagnostic_text_respects_character_limit() {
        let exact = "雪".repeat(MAX_RENDERED_CHARS);
        assert_eq!(bounded_text(&exact).as_ref(), exact.as_str());

        let long = "雪".repeat(MAX_RENDERED_CHARS.saturating_add(1));
        let rendered = bounded_text(&long);
        assert_eq!(rendered.chars().count(), MAX_RENDERED_CHARS);
        assert!(rendered.ends_with(TRUNCATION_MARKER));
        let expected = format!("{}{TRUNCATION_MARKER}", "雪".repeat(237));
        assert_eq!(rendered.as_ref(), expected.as_str());
    }
}
