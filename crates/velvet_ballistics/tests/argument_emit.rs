#![forbid(unsafe_code)]
#![cfg(not(miri))]

#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "../src/cli_postcard.rs"]
mod cli_postcard;

use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn failure(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(args)
        .output()?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    Ok(output.stderr)
}

#[test]
fn invalid_emit_keeps_original_error_in_first_valid_format() -> Result<()> {
    let bytes = failure(&["graph", "--emit=bad", "--emit", "yaml", "--emit=postcard"])?;
    let report: serde_json::Value = serde_saphyr::from_str(std::str::from_utf8(&bytes)?)?;
    assert_eq!(report["kind"], "DiagnosticReport");
    assert_eq!(
        report["message"],
        "invalid argument: unknown emit mode for graph: bad"
    );
    Ok(())
}

#[test]
fn missing_emit_value_does_not_hide_inline_postcard() -> Result<()> {
    let bytes = failure(&["graph", "--emit", "--emit=postcard"])?;
    let (_, report) = cli_postcard::decode_postcard_json(&bytes)?;
    assert_eq!(report["message"], "missing argument: --emit");
    assert_eq!(report["exit_code"], 2);
    Ok(())
}

#[test]
fn unsupported_json_flags_are_errors_even_before_emit() -> Result<()> {
    for flag in ["--json", "--jsonl"] {
        let bytes = failure(&["graph", "workflow.yaml", flag, "--emit=yaml"])?;
        let report: serde_json::Value = serde_saphyr::from_str(std::str::from_utf8(&bytes)?)?;
        assert_eq!(
            report["message"],
            "invalid argument: --json and --jsonl are unsupported; use --emit text|yaml|postcard"
        );
    }
    Ok(())
}

#[test]
fn explicit_text_and_option_terminator_end_format_recovery() -> Result<()> {
    for tail in ["--emit=text", "--"] {
        let bytes = failure(&["graph", "--emit=bad", tail, "--emit=yaml"])?;
        assert!(bytes.starts_with(b"invalid argument: unknown emit mode for graph: bad\n"));
    }
    Ok(())
}

#[test]
fn trace_uses_the_same_mode_domain_for_errors() -> Result<()> {
    let bytes = failure(&["trace", "--emit=bad", "--emit=yaml"])?;
    let report: serde_json::Value = serde_saphyr::from_str(std::str::from_utf8(&bytes)?)?;
    assert_eq!(
        report["message"],
        "invalid argument: unknown emit mode for trace: bad"
    );
    Ok(())
}

#[test]
fn compile_artifact_does_not_select_diagnostic_format() -> Result<()> {
    let bytes = failure(&["compile", "workflow.yaml", "--emit", "yaml"])?;
    assert!(bytes.starts_with(b"missing argument: --out\n"));
    Ok(())
}
