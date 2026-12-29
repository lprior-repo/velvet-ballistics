#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use crate::args::{OutputFormat, VerifyProfile};
use crate::commands_verify::{
    ReplayVerification, VerifyError, VerifyOk, exit_code_for_error, run_verification,
};
use crate::exit_code::CliExitCode;
use crate::file_io::read_file;
use crate::output::write_failure_message;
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

    let mut diagnostics = Vec::new();
    match run_verification(text, &bytes, profile, &mut diagnostics) {
        Ok(result) => {
            if output == OutputFormat::Text {
                outln!("profile: {}", profile.as_str());
                outln!("passed: {}", result.checks.join(","));
                outln!("replay: {}", replay_status(result.replay));
                for warning in &result.warnings {
                    outln!("warning: {warning}");
                }
                outln!("verified");
            } else {
                emit_json_or_return!(&verify_success_report(&result, profile), output);
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            let code = exit_code_for_error(&err);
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
                VerifyError::Compile(errors) => {
                    for e in errors {
                        errln!("compile error: {e}");
                    }
                }
                VerifyError::YamlParse(msg)
                | VerifyError::IrValidation(msg)
                | VerifyError::BudgetPolicy(msg)
                | VerifyError::StorageError(msg)
                | VerifyError::ReplayDivergence(msg) => errln!("{msg}"),
            }
            crate::source_diagnostic::write_diagnostic_blocks(&diagnostics);
            code.into()
        }
    }
}

const fn replay_status(replay: ReplayVerification) -> &'static str {
    match replay {
        ReplayVerification::NotPerformed => "not_performed",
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
            "replay_safe": false,
            "status": replay_status(result.replay)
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
