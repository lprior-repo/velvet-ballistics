//! Additional schema regressions for the formerly disabled agent-context checks.
use crate::{agent_context::build, exit_code::CliExitCode};
use serde_json::Value;

#[test]
fn exit_codes_and_policy_blockers_share_the_cli_registry() -> Result<(), String> {
    let context = build(env!("CARGO_PKG_VERSION"));
    let codes = context
        .get("exit_codes")
        .and_then(Value::as_object)
        .ok_or("missing exit codes")?;
    let policy = context
        .pointer("/known_blockers/policy")
        .and_then(Value::as_array)
        .ok_or("missing policy")?;
    check_assert_eq!(codes.len(), CliExitCode::ALL.len());
    check_assert_eq!(policy.len() + 1, codes.len());
    for code in CliExitCode::ALL {
        let id = u8::from(code);
        check_assert_eq!(
            codes.get(&id.to_string()).and_then(Value::as_str),
            Some(code.description())
        );
        let matches = policy
            .iter()
            .filter(|entry| entry.get("exit_code").is_some_and(|value| *value == id))
            .count();
        check_assert_eq!(matches, usize::from(id != 0));
    }
    Ok(())
}

#[test]
fn escaped_version_round_trips_without_changing_other_fields()
-> Result<(), Box<dyn std::error::Error>> {
    // A NUL consumes six JSON bytes per input byte, the worst escaping ratio.
    // 64 bytes is the historical test case, not a limit enforced by build.
    let mut baseline = build("");
    for version in ["\0".repeat(64), "\"\\\n".repeat(21), "🦀".repeat(16)] {
        let context = build(&version);
        let bytes = serde_json::to_vec(&context)?;
        check_assert_eq!(serde_json::from_slice::<Value>(&bytes)?, context);
        *baseline.get_mut("version").ok_or("missing version")? = Value::String(version);
        check_assert_eq!(context, baseline);
    }
    Ok(())
}

#[test]
fn agent_context_output_size_bounded() -> Result<(), Box<dyn std::error::Error>> {
    // Preserve kani_output_size_bounded's limit, including its escaped input domain.
    for version in [
        env!("CARGO_PKG_VERSION"),
        "",
        &"\0".repeat(64),
        &"\"\\\n".repeat(21),
        &"🦀".repeat(16),
    ] {
        let size = serde_json::to_string(&build(version))?.len();
        check_condition!(size <= 8192, "version {version:?} encoded {size} bytes");
    }
    Ok(())
}
