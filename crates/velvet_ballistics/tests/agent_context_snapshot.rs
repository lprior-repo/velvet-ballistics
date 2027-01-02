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
fn agent_context_envelope_fits_with_maximal_version_escaping()
-> Result<(), Box<dyn std::error::Error>> {
    let output = run_cli(&[OsStr::new("agent-context")]);
    check_condition!(output.status.success());
    let mut envelope: Value = serde_json::from_slice(&output.stdout)?;
    // The unit test checks that only version varies. Each NUL encodes as
    // six JSON bytes, the maximum per input byte over the 64-byte domain.
    *envelope.get_mut("version").ok_or("missing version")? = Value::String("\0".repeat(64));
    let line = format!("{envelope}\n");
    check_condition!(
        line.len() <= 8192,
        "escaped envelope uses {} bytes",
        line.len()
    );
    Ok(())
}

#[test]
fn agent_context_covers_parser_and_query_flags() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_cli(&[OsStr::new("agent-context")]);
    check_condition!(output.status.success());
    check_condition!(output.stderr.is_empty());
    check_condition!(output.stdout.len() <= 8192 && output.stdout.ends_with(b"\n"));
    let schema: Value = serde_json::from_slice(&output.stdout)?;
    let commands = schema
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands")?;
    let expected = "help version agent-context ai-context status system action validate verify explain compile run run-compiled ipc-serve inspect events replay trace retry resume bench-run doctor inspect-pending-ask list-set-aside command-outcome events-with-stats answer graph diff incident submit simulate cancel kill run-flow";
    check_assert_eq!(commands.len(), expected.split_whitespace().count());
    for name in expected.split_whitespace() {
        check_condition!(commands.contains_key(name), "missing {name}");
        let help = run_cli(&[OsStr::new(name), OsStr::new("--help")]);
        check_condition!(help.status.success(), "parser rejected {name}");
    }
    for (name, flag, spec) in [
        ("ipc-serve", "--checkpoint-every-rows", "u64"),
        ("ipc-serve", "--checkpoint-max-bytes", "1..=1048576"),
        ("ipc-serve", "--checkpoint-mode", "shadow|on"),
        ("inspect-pending-ask", "--socket", "path"),
        ("cancel", "--socket", "path"),
        ("answer", "--socket", "path"),
        ("list-set-aside", "--limit", "u32"),
        ("command-outcome", "--ticket", "u64!"),
        ("events-with-stats", "--from-sequence", "u64"),
    ] {
        check_assert_eq!(
            commands
                .get(name)
                .and_then(|cmd| cmd.get("flags"))
                .and_then(|flags| flags.get(flag))
                .ok_or_else(|| format!("missing {name} {flag}"))?,
            spec,
            "{name} {flag}"
        );
    }
    for name in [
        "list-set-aside",
        "command-outcome",
        "events-with-stats",
        "kill",
    ] {
        let command = commands.get(name).ok_or(name)?;
        check_assert_eq!(
            command.get("positionals").ok_or("positionals")?,
            &serde_json::json!(["run_id"])
        );
        check_assert_eq!(command.pointer("/flags/--db").ok_or("--db")?, "path!");
    }
    Ok(())
}

#[test]
fn advertised_checkpoint_and_query_domains_reject_invalid_cli_values()
-> Result<(), Box<dyn std::error::Error>> {
    for (args, expected) in [
        (
            "ipc-serve --socket /dev/null/socket --db /dev/null/db --checkpoint-mode unsafe",
            "--checkpoint-mode must be shadow or on",
        ),
        (
            "ipc-serve --socket /dev/null/socket --db /dev/null/db --checkpoint-max-bytes 1048577",
            "--checkpoint-max-bytes must be in 1..=1048576",
        ),
        (
            "ipc-serve --socket /dev/null/socket --db /dev/null/db --checkpoint-every-rows bad",
            "--checkpoint-every-rows requires a nonnegative u64",
        ),
        (
            "list-set-aside 7 --db /dev/null/db --limit 4294967296",
            "--limit must be an unsigned integer",
        ),
        (
            "events-with-stats 7 --db /dev/null/db --from-sequence bad",
            "--from-sequence must be an unsigned integer",
        ),
        (
            "command-outcome 7 --db /dev/null/db --ticket bad",
            "--ticket must be an unsigned integer",
        ),
    ] {
        let output = run_cli(&args.split_whitespace().map(OsStr::new).collect::<Vec<_>>());
        check_assert_eq!(output.status.code(), Some(2), "{args}");
        check_condition!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr)?;
        check_condition!(
            stderr.starts_with(&format!("invalid argument: {expected}\n")),
            "{args}: {stderr}"
        );
    }
    Ok(())
}
