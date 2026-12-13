//! Workflow verification command and helpers.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use crate::args::{OutputFormat, VerifyProfile};
use crate::commands_verify::{VerifyError, VerifyOk, exit_code_for_error, run_verification};
use crate::exit_code::CliExitCode;
use crate::file_io::read_file;
use crate::output::{json_error, write_failure_message};
use crate::output_utils::write_stdout_line;

macro_rules! outln {
    ($($arg:tt)*) => {{
        write_stdout_line(format_args!($($arg)*));
    }};
}

macro_rules! errln {
    ($($arg:tt)*) => {{
        crate::output_utils::write_stderr_line(format_args!($($arg)*));
    }};
}

/// Run the `verify` command: full static analysis pipeline.
///
/// Returns `ExitCode` based on verification result.
pub(crate) fn cmd_verify(
    workflow: &Path,
    profile: VerifyProfile,
    output: OutputFormat,
) -> ExitCode {
    let bytes = match read_file(workflow, output, CliExitCode::ValidationFailed) {
        Ok(b) => b,
        Err(code) => return code,
    };

    let text = match std::str::from_utf8(&bytes) {
        Ok(t) => t,
        Err(e) => {
            write_failure_message(
                &format!("file is not valid UTF-8: {e}"),
                output,
                CliExitCode::ValidationFailed,
            );
            return CliExitCode::ValidationFailed.into();
        }
    };

    match run_verification(text, &bytes, profile) {
        Ok(result) => {
            if output == OutputFormat::Text {
                outln!("passed: {}", result.checks.join(","));
                outln!("verified");
            } else {
                emit_json_or_return!(&verify_success_report(&result, profile), output);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            let code = exit_code_for_error(&err);
            let diagnostics = verify_source_diagnostics(text, &bytes);
            if output != OutputFormat::Text {
                crate::source_diagnostic::write_workflow_failure(
                    &verify_error_message(&err),
                    &diagnostics,
                    output,
                    code,
                );
                return code.into();
            }
            match &err {
                VerifyError::YamlParse(msg) => {
                    if output != OutputFormat::Text {
                        json_error(
                            &serde_json::json!({
                                "success": false,
                                "profile": profile.as_str(),
                                "error": msg
                            }),
                            output,
                        );
                    } else {
                        errln!("{msg}");
                    }
                }
                VerifyError::Compile(errors) => {
                    if output != OutputFormat::Text {
                        json_error(
                            &serde_json::json!({
                                "success": false,
                                "profile": profile.as_str(),
                                "error": "compilation failed",
                                "errors": errors
                            }),
                            output,
                        );
                    } else {
                        for e in errors {
                            errln!("compile error: {e}");
                        }
                    }
                }
                VerifyError::IrValidation(msg) => {
                    if output != OutputFormat::Text {
                        json_error(
                            &serde_json::json!({
                                "success": false,
                                "profile": profile.as_str(),
                                "error": msg
                            }),
                            output,
                        );
                    } else {
                        errln!("{msg}");
                    }
                }
                VerifyError::BudgetPolicy(msg) => {
                    if output != OutputFormat::Text {
                        json_error(
                            &serde_json::json!({
                                "success": false,
                                "profile": profile.as_str(),
                                "error": msg
                            }),
                            output,
                        );
                    } else {
                        errln!("{msg}");
                    }
                }
                VerifyError::StorageError(msg) => {
                    if output != OutputFormat::Text {
                        json_error(
                            &serde_json::json!({
                                "success": false,
                                "profile": profile.as_str(),
                                "error": msg
                            }),
                            output,
                        );
                    } else {
                        errln!("{msg}");
                    }
                }
                VerifyError::ReplayDivergence(msg) => {
                    if output != OutputFormat::Text {
                        json_error(
                            &serde_json::json!({
                                "success": false,
                                "profile": profile.as_str(),
                                "error": msg
                            }),
                            output,
                        );
                    } else {
                        errln!("{msg}");
                    }
                }
            }
            crate::source_diagnostic::write_diagnostic_blocks(&diagnostics);
            code.into()
        }
    }
}

/// Re-derives source-aware diagnostics for a failed verification.
///
/// `run_verification` reports failures as strings, so the typed errors are
/// re-derived from the source on this cold failure path. Returns empty
/// diagnostics when parsing and compilation succeed (e.g. IR validation,
/// budget policy, storage, or replay failures), leaving the failure output
/// unchanged.
fn verify_source_diagnostics(
    text: &str,
    bytes: &[u8],
) -> Vec<vb_compile::source_diagnostics::SourceDiagnostic> {
    match vb_compile::parse_workflow_source(text) {
        Err(error) => vec![vb_compile::source_diagnostics::diagnose_yaml(bytes, &error)],
        Ok(_) => match vb_compile::compile_workflow(bytes) {
            Err(errors) => vb_compile::source_diagnostics::diagnose(bytes, &errors.0),
            Ok(_) => Vec::new(),
        },
    }
}

pub(crate) fn verify_success_report(
    result: &VerifyOk,
    profile: VerifyProfile,
) -> serde_json::Value {
    serde_json::json!({
        "schema_version": crate::cli_envelope::SCHEMA_VERSION,
        "kind": "verify_report",
        "success": true,
        "profile": profile.as_str(),
        "digest": result.digest_hex.as_str(),
        "node_count": result.node_count,
        "checks": &result.checks,
        "warnings": &result.warnings,
        "artifact": {
            "source_digest_hex": result.digest_hex.as_str(),
            "ir_digest_hex": result.digest_hex.as_str(),
            "node_count": result.node_count
        },
        "replay": {
            "gates_passed": &result.checks,
            "gate_sequence": &result.checks,
            "replay_safe": true
        },
        "durability": {
            "profile": "none",
            "journal_written": false
        },
        "repair_hints": [],
        "exit_code": cli_exit_code_number(CliExitCode::Success)
    })
}

pub(crate) fn verify_error_message(err: &VerifyError) -> String {
    match err {
        // NOTE: YamlParse already carries the "YAML parse error: " prefix from
        // run_verification; do not add it again (structured-emit honesty).
        VerifyError::YamlParse(msg) => msg.clone(),
        VerifyError::Compile(errors) => {
            let mut s = String::from("compilation failed:\n");
            for e in errors {
                s.push_str(&format!("  {e}\n"));
            }
            s
        }
        VerifyError::IrValidation(msg) => format!("IR validation error: {msg}"),
        VerifyError::BudgetPolicy(msg) => format!("budget policy violation: {msg}"),
        VerifyError::StorageError(msg) => format!("storage error: {msg}"),
        VerifyError::ReplayDivergence(msg) => format!("replay divergence: {msg}"),
    }
}

fn cli_exit_code_number(code: CliExitCode) -> u8 {
    code.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_parse_message_keeps_single_prefix() {
        let message = verify_error_message(&VerifyError::YamlParse(
            "YAML parse error: empty source".into(),
        ));
        assert_eq!(message, "YAML parse error: empty source");
    }
}
