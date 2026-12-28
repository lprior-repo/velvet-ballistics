#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use serde_json::Value;
use std::ffi::OsStr;
use std::process::Output;

fn run_cli(args: &[&OsStr]) -> Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
    command.args(args);
    let output = command.output();
    assert!(
        output.is_ok(),
        "failed to execute velvet-ballistics: {output:?}"
    );
    output.unwrap_or_else(|_| std::process::abort())
}

fn parse_json(bytes: &[u8], channel: &str) -> Value {
    let parsed = serde_json::from_slice::<Value>(bytes);
    assert!(
        parsed.is_ok(),
        "{channel} must contain valid JSON; bytes={}",
        String::from_utf8_lossy(bytes)
    );
    parsed.unwrap_or(Value::Null)
}

#[test]
fn agent_context_output_is_deterministic() {
    let first = run_cli(&[OsStr::new("agent-context")]);
    let second = run_cli(&[OsStr::new("agent-context")]);

    assert_eq!(first.status.code(), Some(0), "agent-context must exit 0");
    assert_eq!(second.status.code(), Some(0), "agent-context must exit 0");

    let first_stdout = String::from_utf8_lossy(&first.stdout);
    let second_stdout = String::from_utf8_lossy(&second.stdout);

    assert_eq!(
        first_stdout, second_stdout,
        "agent-context output must be deterministic across runs"
    );
}

#[test]
fn agent_context_matches_snapshot() {
    let output = run_cli(&[OsStr::new("agent-context")]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "agent-context must exit 0; stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(
        output.stdout.len() <= 8192,
        "agent-context exceeded 8 KiB including its envelope and newline"
    );
    let actual = parse_json(&output.stdout, "stdout");

    let snapshot_bytes = include_bytes!("snapshots/agent_context.json");
    let snapshot = parse_json(snapshot_bytes, "snapshot");

    assert_eq!(
        actual, snapshot,
        "agent-context output must match stored snapshot"
    );
}

#[test]
fn agent_context_has_required_top_level_fields() {
    let output = run_cli(&[OsStr::new("agent-context")]);
    let actual = parse_json(&output.stdout, "stdout");

    assert!(actual.get("schema_version").is_some());
    assert!(actual.get("kind").is_some());
    assert!(actual.get("cli").is_some());
    assert!(actual.get("version").is_some());
    assert!(actual.get("active_gates").is_some());
    assert!(actual.get("known_blockers").is_some());
}

#[test]
fn agent_context_has_agent_context_command() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_cli(&[OsStr::new("agent-context")]);
    let actual = parse_json(&output.stdout, "stdout");

    let commands = actual
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;
    check_condition!(
        commands.contains_key("agent-context"),
        "commands must include agent-context"
    );
    Ok(())
}

#[test]
fn agent_context_stderr_is_empty_on_success() {
    let output = run_cli(&[OsStr::new("agent-context")]);

    assert_eq!(output.status.code(), Some(0), "agent-context must exit 0");
    assert!(
        output.stderr.is_empty(),
        "agent-context success must not emit on stderr"
    );
}

#[test]
fn agent_context_envelope_fits_with_maximal_version_escaping() -> Result<(), serde_json::Error> {
    let output = run_cli(&[OsStr::new("agent-context")]);
    assert!(output.status.success());
    let mut envelope: Value = serde_json::from_slice(&output.stdout)?;
    // The unit test checks that only version varies. Each NUL encodes as
    // six JSON bytes, the maximum per input byte over the 64-byte domain.
    envelope["version"] = Value::String("\0".repeat(64));
    let line = format!("{envelope}\n");
    assert!(
        line.len() <= 8192,
        "escaped envelope uses {} bytes",
        line.len()
    );
    Ok(())
}
