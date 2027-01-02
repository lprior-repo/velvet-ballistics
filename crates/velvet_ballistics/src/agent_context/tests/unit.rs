use crate::agent_context::build;
use serde_json::Value;

#[test]
fn build_has_versioned_schema_and_yaml_emit_flag() {
    let context = build("0.1.0");

    assert_eq!(
        context
            .get("schema_version")
            .and_then(serde_json::Value::as_str),
        Some("1")
    );
    assert_eq!(
        context
            .get("agent_contract")
            .and_then(|contract| contract.get("structured_output_flag"))
            .and_then(serde_json::Value::as_str),
        Some("--emit yaml")
    );
}

#[test]
fn context_exposes_agent_context_command() {
    let context = build("0.1.0");
    let command = context
        .get("commands")
        .and_then(|commands| commands.get("agent-context"));

    assert!(command.is_some());
}

#[test]
fn build_has_agent_context_kind() {
    let context = build("0.1.0");
    assert_eq!(
        context.get("kind").and_then(Value::as_str),
        Some("AgentContext")
    );
}

#[test]
fn build_has_cli_name() {
    let context = build("0.1.0");
    assert_eq!(
        context.get("cli").and_then(Value::as_str),
        Some("velvet-ballistics")
    );
}

#[test]
fn build_has_binary_aliases() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let aliases = context
        .get("binary_aliases")
        .and_then(Value::as_array)
        .ok_or("binary_aliases must be an array")?;
    check_condition!(
        aliases
            .iter()
            .any(|v| v.as_str() == Some("velvet-ballistics"))
    );
    check_condition!(!aliases.iter().any(|v| v.as_str() == Some("vb")));
    Ok(())
}

#[test]
fn build_has_language_version() {
    let context = build("0.1.0");
    assert_eq!(
        context.get("language_version").and_then(Value::as_str),
        Some("velvet-ballistics/v1")
    );
}

#[test]
fn build_version_matches_input() {
    let context = build("1.2.3");
    assert_eq!(
        context.get("version").and_then(Value::as_str),
        Some("1.2.3")
    );
}

#[test]
fn agent_contract_has_required_fields() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let contract = context
        .get("agent_contract")
        .and_then(Value::as_object)
        .ok_or("agent_contract must be an object")?;

    check_condition!(contract.contains_key("non_interactive_by_default"));
    check_condition!(contract.contains_key("prompt_bypass_flag"));
    check_condition!(contract.contains_key("structured_output_flag"));
    check_condition!(contract.contains_key("machine_output_flag"));
    check_condition!(!contract.contains_key("streaming_output_flag"));
    check_condition!(contract.contains_key("stdout"));
    check_condition!(contract.contains_key("stderr"));
    check_condition!(contract.contains_key("ansi_when_non_tty"));
    check_condition!(contract.contains_key("bounded_output_required"));
    check_condition!(contract.contains_key("destructive_operations_require_explicit_flag"));
    check_condition!(contract.contains_key("mutation_responses_return_identifiers"));
    Ok(())
}

#[test]
fn vocabulary_policy_has_canonical_flags() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let policy = context
        .get("vocabulary_policy")
        .and_then(Value::as_object)
        .ok_or("vocabulary_policy must be an object")?;

    check_condition!(policy.contains_key("canonical_output_flag"));
    check_condition!(policy.contains_key("canonical_output_values"));
    check_condition!(policy.contains_key("canonical_destructive_bypass_flag"));
    check_condition!(policy.contains_key("canonical_resource_verbs"));
    check_condition!(policy.contains_key("banned_verbs"));
    check_condition!(policy.contains_key("banned_flags"));
    Ok(())
}

#[test]
fn exit_codes_covers_zero_through_nine() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let exit_codes = context
        .get("exit_codes")
        .and_then(Value::as_object)
        .ok_or("exit_codes must be an object")?;

    for code in 0..=9 {
        let key = format!("{}", code);
        check_condition!(
            exit_codes.contains_key(&key),
            "exit code {} must be defined",
            code
        );
    }
    Ok(())
}

#[test]
fn enums_has_emit_durability_verify_profile() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let enums = context
        .get("enums")
        .and_then(Value::as_object)
        .ok_or("enums must be an object")?;

    check_condition!(enums.contains_key("emit"));
    check_condition!(enums.contains_key("durability"));
    check_condition!(enums.contains_key("verify_profile"));
    Ok(())
}

#[test]
fn commands_has_validate() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let commands = context
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;

    check_condition!(commands.contains_key("validate"));
    Ok(())
}

#[test]
fn commands_has_compile() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let commands = context
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;

    check_condition!(commands.contains_key("compile"));
    Ok(())
}

#[test]
fn commands_has_run() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let commands = context
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;

    check_condition!(commands.contains_key("run"));
    Ok(())
}

#[test]
fn planned_agent_primitives_has_async_wait_flag() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let primitives = context
        .get("planned_agent_primitives")
        .and_then(Value::as_object)
        .ok_or("planned_agent_primitives must be an object")?;

    check_condition!(primitives.contains_key("async_wait_flag"));
    check_condition!(primitives.contains_key("jobs_commands"));
    check_condition!(primitives.contains_key("profile_commands"));
    check_condition!(primitives.contains_key("delivery_flag"));
    check_condition!(primitives.contains_key("feedback_command"));
    Ok(())
}

#[test]
fn active_gates_has_validation() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let gates = context
        .get("active_gates")
        .and_then(Value::as_object)
        .ok_or("active_gates must be an object")?;

    check_condition!(gates.contains_key("validation"));
    check_condition!(gates.contains_key("verification"));
    check_condition!(gates.contains_key("compilation"));
    check_condition!(gates.contains_key("admission"));
    check_condition!(gates.contains_key("durability"));
    Ok(())
}

#[test]
fn known_blockers_has_policy_category() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let blockers = context
        .get("known_blockers")
        .and_then(Value::as_object)
        .ok_or("known_blockers must be an object")?;

    check_condition!(blockers.contains_key("policy"));
    check_condition!(blockers.contains_key("resource"));
    check_condition!(blockers.contains_key("capability"));
    Ok(())
}

#[test]
fn known_blockers_policy_covers_all_exit_codes() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let blockers = context
        .get("known_blockers")
        .and_then(Value::as_object)
        .ok_or("known_blockers must be an object")?;
    let policy = blockers
        .get("policy")
        .and_then(Value::as_array)
        .ok_or("policy must be an array")?;

    check_assert_eq!(policy.len(), 9);
    Ok(())
}

#[test]
fn known_blockers_resource_has_three_entries() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let blockers = context
        .get("known_blockers")
        .and_then(Value::as_object)
        .ok_or("known_blockers must be an object")?;
    let resource = blockers
        .get("resource")
        .and_then(Value::as_array)
        .ok_or("resource must be an array")?;

    check_assert_eq!(resource.len(), 3);
    Ok(())
}

#[test]
fn known_blockers_capability_has_three_entries() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let blockers = context
        .get("known_blockers")
        .and_then(Value::as_object)
        .ok_or("known_blockers must be an object")?;
    let capability = blockers
        .get("capability")
        .and_then(Value::as_array)
        .ok_or("capability must be an array")?;

    check_assert_eq!(capability.len(), 3);
    Ok(())
}

#[test]
fn build_is_deterministic() {
    let first = build("0.1.0");
    let second = build("0.1.0");
    assert_eq!(first, second);
}

#[test]
fn build_with_empty_version() {
    let context = build("");
    assert_eq!(context.get("version").and_then(Value::as_str), Some(""));
}

#[test]
fn build_with_arbitrary_version() {
    let context = build("abc-123.def_456");
    assert_eq!(
        context.get("version").and_then(Value::as_str),
        Some("abc-123.def_456")
    );
}

#[test]
fn build_has_all_expected_top_level_keys() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let expected = [
        "active_gates",
        "agent_contract",
        "binary_aliases",
        "cli",
        "commands",
        "enums",
        "exit_codes",
        "kind",
        "known_blockers",
        "language_version",
        "planned_agent_primitives",
        "schema_version",
        "version",
        "vocabulary_policy",
    ];
    let obj = context.as_object().ok_or("top-level must be an object")?;
    for key in &expected {
        check_condition!(
            obj.contains_key(*key),
            "top-level key '{}' must be present",
            key
        );
    }
    check_assert_eq!(obj.len(), expected.len(), "no unexpected top-level keys");
    Ok(())
}

#[test]
fn build_serializes_to_valid_json() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let encoded = serde_json::to_string(&context)?;
    let parsed: Value = serde_json::from_str(&encoded)?;
    check_assert_eq!(parsed, context);
    Ok(())
}

#[test]
fn build_output_is_not_null() {
    let context = build("0.1.0");
    assert!(!context.is_null());
}

#[test]
fn build_with_semver_like_version() {
    let context = build("2.0.0-rc.1+build.2024");
    assert_eq!(
        context.get("version").and_then(Value::as_str),
        Some("2.0.0-rc.1+build.2024")
    );
}

#[test]
fn build_with_unicode_version() {
    let context = build("vérsîon-テスト");
    assert_eq!(
        context.get("version").and_then(Value::as_str),
        Some("vérsîon-テスト")
    );
}

#[test]
fn active_gates_validation_is_required_and_has_gate() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let gates = context
        .get("active_gates")
        .and_then(Value::as_object)
        .ok_or("active_gates must be an object")?;

    let validation = gates
        .get("validation")
        .and_then(Value::as_object)
        .ok_or("validation must be an object")?;
    check_assert_eq!(
        validation.get("required").and_then(Value::as_bool),
        Some(true)
    );
    check_assert_eq!(
        validation.get("gate").and_then(Value::as_str),
        Some("vb_validate")
    );
    Ok(())
}

#[test]
fn active_gates_durability_is_not_required() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let gates = context
        .get("active_gates")
        .and_then(Value::as_object)
        .ok_or("active_gates must be an object")?;

    let durability = gates
        .get("durability")
        .and_then(Value::as_object)
        .ok_or("durability must be an object")?;
    check_assert_eq!(
        durability.get("required").and_then(Value::as_bool),
        Some(false)
    );
    Ok(())
}

#[test]
fn active_gates_all_required_gates_are_true() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let gates = context
        .get("active_gates")
        .and_then(Value::as_object)
        .ok_or("active_gates must be an object")?;

    let required_gates = ["validation", "verification", "compilation", "admission"];
    for gate_name in &required_gates {
        let gate = gates
            .get(*gate_name)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("gate '{}' must be an object", gate_name))?;
        check_assert_eq!(
            gate.get("required").and_then(Value::as_bool),
            Some(true),
            "gate '{}' must be required",
            gate_name
        );
    }
    Ok(())
}

#[test]
fn known_blockers_policy_entries_have_category_and_exit_code()
-> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let policy = context
        .pointer("/known_blockers/policy")
        .and_then(Value::as_array)
        .ok_or("policy must be an array")?;

    let expected: [(i64, &str); 9] = [
        (1, "runtime_failed"),
        (2, "validation_failed"),
        (3, "compile_failed"),
        (4, "verification_failed"),
        (5, "storage_error"),
        (6, "ipc_error"),
        (7, "action_policy_error"),
        (8, "replay_divergence"),
        (9, "lifecycle_error"),
    ];

    for (i, entry) in policy.iter().enumerate() {
        let obj = entry.as_object().ok_or("policy entry must be an object")?;
        check_assert_eq!(
            obj.get("category").and_then(Value::as_str),
            Some(expected.get(i).ok_or("extra policy entry")?.1)
        );
        check_assert_eq!(
            obj.get("exit_code").and_then(Value::as_i64),
            Some(expected.get(i).ok_or("extra policy entry")?.0)
        );
    }
    Ok(())
}

#[test]
fn known_blockers_resource_entries_have_category() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let resource = context
        .pointer("/known_blockers/resource")
        .and_then(Value::as_array)
        .ok_or("resource must be an array")?;

    let expected = [
        "slot_count_exceeded",
        "input_index_out_of_range",
        "journal_capacity",
    ];
    for (i, entry) in resource.iter().enumerate() {
        check_assert_eq!(
            entry.get("category").and_then(Value::as_str),
            Some(*expected.get(i).ok_or("extra blocker entry")?)
        );
    }
    Ok(())
}

#[test]
fn known_blockers_capability_entries_have_category() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let capability = context
        .pointer("/known_blockers/capability")
        .and_then(Value::as_array)
        .ok_or("capability must be an array")?;

    let expected = [
        "unregistered_action",
        "missing_capability",
        "capability_mismatch",
    ];
    for (i, entry) in capability.iter().enumerate() {
        check_assert_eq!(
            entry.get("category").and_then(Value::as_str),
            Some(*expected.get(i).ok_or("extra blocker entry")?)
        );
    }
    Ok(())
}

#[test]
fn exit_codes_have_correct_description_mapping() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let exit_codes = context
        .get("exit_codes")
        .and_then(Value::as_object)
        .ok_or("exit_codes must be an object")?;

    let expected: [(i64, &str); 10] = [
        (0, "success"),
        (1, "runtime failed"),
        (2, "validation failed"),
        (3, "compile failed"),
        (4, "verification failed"),
        (5, "storage error"),
        (6, "ipc error"),
        (7, "action policy error"),
        (8, "replay divergence"),
        (9, "lifecycle error"),
    ];

    for (code, desc) in &expected {
        let key = code.to_string();
        check_assert_eq!(exit_codes.get(&key).and_then(Value::as_str), Some(*desc));
    }
    Ok(())
}

#[test]
fn enums_emit_has_correct_values() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let emit = context
        .pointer("/enums/emit")
        .and_then(Value::as_array)
        .ok_or("emit must be an array")?;
    let values: Vec<&str> = emit.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(values, vec!["ir", "yaml", "postcard"]);
    Ok(())
}

#[test]
fn enums_durability_has_correct_values() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let durability = context
        .pointer("/enums/durability")
        .and_then(Value::as_array)
        .ok_or("durability must be an array")?;
    let values: Vec<&str> = durability.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(values, vec!["strict", "journaled", "none"]);
    Ok(())
}

#[test]
fn enums_verify_profile_has_correct_values() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let verify = context
        .pointer("/enums/verify_profile")
        .and_then(Value::as_array)
        .ok_or("verify_profile must be an array")?;
    let values: Vec<&str> = verify.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(values, vec!["quick", "standard", "full"]);
    Ok(())
}

#[test]
fn commands_includes_all_expected_names() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let commands = context
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;

    let expected = [
        "agent-context",
        "answer",
        "bench-run",
        "compile",
        "diff",
        "doctor",
        "events",
        "explain",
        "graph",
        "incident",
        "inspect",
        "inspect-pending-ask",
        "ipc-serve",
        "list-set-aside",
        "command-outcome",
        "events-with-stats",
        "replay",
        "resume",
        "retry",
        "run",
        "run-compiled",
        "run-flow",
        "simulate",
        "submit",
        "trace",
        "validate",
        "verify",
    ];
    for name in &expected {
        check_condition!(
            commands.contains_key(*name),
            "command '{}' must be present",
            name
        );
    }
    Ok(())
}

#[test]
fn command_count_is_stable() -> Result<(), String> {
    let context = build("0.1.0");
    let commands = context
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;
    check_assert_eq!(commands.len(), 35);
    Ok(())
}

#[test]
fn command_agent_context_has_summary_and_outputs() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let cmd = context
        .pointer("/commands/agent-context")
        .and_then(Value::as_object)
        .ok_or("agent-context command must be an object")?;

    check_assert_eq!(
        cmd.get("summary").and_then(Value::as_str),
        Some("CLI schema")
    );
    let outputs = cmd
        .get("outputs")
        .and_then(Value::as_array)
        .ok_or("outputs must be an array")?;
    check_assert_eq!(
        outputs.iter().filter_map(Value::as_str).collect::<Vec<_>>(),
        vec!["json"]
    );
    Ok(())
}

#[test]
fn command_compile_has_emit_flag_required() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let flags = context
        .pointer("/commands/compile/flags")
        .and_then(Value::as_object)
        .ok_or("flags must be an object")?;
    let emit = flags
        .get("--emit")
        .and_then(Value::as_object)
        .ok_or("--emit must be an object")?;
    check_assert_eq!(emit.get("required").and_then(Value::as_bool), Some(true));
    check_assert_eq!(emit.get("type").and_then(Value::as_str), Some("enum"));
    Ok(())
}

#[test]
fn command_run_has_input_bin_flag_required() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let flags = context
        .pointer("/commands/run/flags")
        .and_then(Value::as_object)
        .ok_or("flags must be an object")?;
    let input_bin = flags
        .get("--input-bin")
        .and_then(Value::as_object)
        .ok_or("--input-bin must be an object")?;
    check_assert_eq!(
        input_bin.get("required").and_then(Value::as_bool),
        Some(true)
    );
    check_assert_eq!(input_bin.get("type").and_then(Value::as_str), Some("path"));
    Ok(())
}

#[test]
fn command_ipc_serve_has_socket_and_db_flags_required() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let flags = context
        .pointer("/commands/ipc-serve/flags")
        .and_then(Value::as_object)
        .ok_or("flags must be an object")?;
    for flag_name in &["--socket", "--db"] {
        let flag = flags
            .get(*flag_name)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{} must be an object", flag_name))?;
        check_assert_eq!(flag.get("required").and_then(Value::as_bool), Some(true));
        check_assert_eq!(flag.get("type").and_then(Value::as_str), Some("path"));
    }
    Ok(())
}

#[test]
fn command_replay_has_run_id_positional() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let pos = context
        .pointer("/commands/replay/positionals")
        .and_then(Value::as_array)
        .ok_or("positionals must be an array")?;
    check_assert_eq!(
        pos.iter().filter_map(Value::as_str).collect::<Vec<_>>(),
        vec!["run_id"]
    );
    Ok(())
}

#[test]
fn vocabulary_policy_canonical_output_flag_is_dash_dash_emit() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/vocabulary_policy/canonical_output_flag")
            .and_then(Value::as_str),
        Some("--emit")
    );
}

#[test]
fn vocabulary_policy_canonical_output_values_are_text_yaml_postcard()
-> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let values = context
        .pointer("/vocabulary_policy/canonical_output_values")
        .and_then(Value::as_array)
        .ok_or("canonical_output_values must be an array")?
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();

    check_assert_eq!(values, vec!["text", "yaml", "postcard"]);
    Ok(())
}

#[test]
fn vocabulary_policy_canonical_destructive_bypass_flag_is_dash_dash_force() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/vocabulary_policy/canonical_destructive_bypass_flag")
            .and_then(Value::as_str),
        Some("--force")
    );
}

#[test]
fn vocabulary_policy_canonical_resource_verbs_has_correct_values()
-> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let verbs = context
        .pointer("/vocabulary_policy/canonical_resource_verbs")
        .and_then(Value::as_array)
        .ok_or("canonical_resource_verbs must be an array")?;
    let values: Vec<&str> = verbs.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(values, vec!["get", "list", "create", "update", "delete"]);
    Ok(())
}

#[test]
fn vocabulary_policy_banned_verbs_has_correct_values() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let verbs = context
        .pointer("/vocabulary_policy/banned_verbs")
        .and_then(Value::as_array)
        .ok_or("banned_verbs must be an array")?;
    let values: Vec<&str> = verbs.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(values, vec!["info", "ls"]);
    Ok(())
}

#[test]
fn vocabulary_policy_banned_flags_has_correct_values() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let flags = context
        .pointer("/vocabulary_policy/banned_flags")
        .and_then(Value::as_array)
        .ok_or("banned_flags must be an array")?;
    let values: Vec<&str> = flags.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(
        values,
        vec![
            "--json",
            "--jsonl",
            "--format=json",
            "--output=json",
            "--skip-confirmations"
        ]
    );
    Ok(())
}

#[test]
fn agent_contract_non_interactive_by_default_is_true() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/non_interactive_by_default")
            .and_then(Value::as_bool),
        Some(true)
    );
}

#[test]
fn agent_contract_ansi_when_non_tty_is_false() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/ansi_when_non_tty")
            .and_then(Value::as_bool),
        Some(false)
    );
}

#[test]
fn agent_contract_bounded_output_required_is_true() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/bounded_output_required")
            .and_then(Value::as_bool),
        Some(true)
    );
}

#[test]
fn agent_contract_destructive_operations_require_explicit_flag_is_true() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/destructive_operations_require_explicit_flag")
            .and_then(Value::as_bool),
        Some(true)
    );
}

#[test]
fn agent_contract_mutation_responses_return_identifiers_is_true() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/mutation_responses_return_identifiers")
            .and_then(Value::as_bool),
        Some(true)
    );
}

#[test]
fn agent_contract_stdout_is_data_only() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/stdout")
            .and_then(Value::as_str),
        Some("data only")
    );
}

#[test]
fn agent_contract_stderr_is_diagnostics_only() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/stderr")
            .and_then(Value::as_str),
        Some("diagnostics only")
    );
}

#[test]
fn agent_contract_prompt_bypass_flag_is_dash_dash_force() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/prompt_bypass_flag")
            .and_then(Value::as_str),
        Some("--force")
    );
}

#[test]
fn agent_contract_machine_output_flag_is_dash_dash_emit_postcard() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/machine_output_flag")
            .and_then(Value::as_str),
        Some("--emit postcard")
    );
}

#[test]
fn agent_contract_structured_output_flag_is_dash_dash_emit_yaml() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/agent_contract/structured_output_flag")
            .and_then(Value::as_str),
        Some("--emit yaml")
    );
}

#[test]
fn planned_agent_primitives_async_wait_flag_is_dash_dash_wait() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/planned_agent_primitives/async_wait_flag")
            .and_then(Value::as_str),
        Some("--wait")
    );
}

#[test]
fn planned_agent_primitives_jobs_commands_has_correct_values()
-> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let cmds = context
        .pointer("/planned_agent_primitives/jobs_commands")
        .and_then(Value::as_array)
        .ok_or("jobs_commands must be an array")?;
    let values: Vec<&str> = cmds.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(values, vec!["jobs list", "jobs get", "jobs prune"]);
    Ok(())
}

#[test]
fn planned_agent_primitives_delivery_flag_is_dash_dash_deliver() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/planned_agent_primitives/delivery_flag")
            .and_then(Value::as_str),
        Some("--deliver")
    );
}

#[test]
fn planned_agent_primitives_feedback_command_is_feedback() {
    let context = build("0.1.0");
    assert_eq!(
        context
            .pointer("/planned_agent_primitives/feedback_command")
            .and_then(Value::as_str),
        Some("feedback")
    );
}

#[test]
fn planned_agent_primitives_profile_commands_has_correct_values()
-> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let cmds = context
        .pointer("/planned_agent_primitives/profile_commands")
        .and_then(Value::as_array)
        .ok_or("profile_commands must be an array")?;
    let values: Vec<&str> = cmds.iter().filter_map(Value::as_str).collect();
    check_assert_eq!(
        values,
        vec![
            "profile save",
            "profile list",
            "profile show",
            "profile delete"
        ]
    );
    Ok(())
}

#[test]
fn build_from_different_versions_produce_identical_structure() {
    let a = build("0.1.0");
    let b = build("9.9.9");

    let a_without_version = remove_key(&a, "version");
    let b_without_version = remove_key(&b, "version");
    assert_eq!(
        a_without_version, b_without_version,
        "only the 'version' field should differ between calls"
    );
}

#[test]
fn command_all_have_summary_field() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let commands = context
        .get("commands")
        .and_then(Value::as_object)
        .ok_or("commands must be an object")?;

    for (name, cmd) in commands.iter() {
        check_condition!(
            cmd.get("summary").and_then(Value::as_str).is_some(),
            "command '{}' must have a summary",
            name
        );
    }
    Ok(())
}

#[test]
fn command_answer_describes_current_slot_selector_and_required_database()
-> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let flags = context
        .pointer("/commands/answer/flags")
        .and_then(Value::as_object)
        .ok_or("flags must be an object")?;

    for (flag_name, kind) in [
        ("--slot", "u16"),
        ("--boundary-seq", "u64"),
        ("--value", "path"),
    ] {
        let expected = serde_json::json!({"type": kind, "required": true});
        check_assert_eq!(flags.get(flag_name), Some(&expected), "{flag_name}");
    }
    check_assert_eq!(flags.get("--step"), None);
    check_assert_eq!(flags.get("--value-file"), None);
    check_assert_eq!(
        flags.get("--db").and_then(|flag| flag.get("required")),
        Some(&Value::Bool(true))
    );
    Ok(())
}

#[test]
fn command_submit_has_durability_flag_required() -> Result<(), Box<dyn std::error::Error>> {
    let context = build("0.1.0");
    let flags = context
        .pointer("/commands/submit/flags")
        .and_then(Value::as_object)
        .ok_or("flags must be an object")?;
    let durability = flags
        .get("--durability")
        .and_then(Value::as_object)
        .ok_or("--durability must be an object")?;
    check_assert_eq!(
        durability.get("required").and_then(Value::as_bool),
        Some(true)
    );
    check_assert_eq!(durability.get("type").and_then(Value::as_str), Some("enum"));
    Ok(())
}

fn remove_key(value: &Value, key: &str) -> Value {
    match value {
        Value::Object(map) => {
            let filtered: serde_json::Map<_, _> = map
                .iter()
                .filter(|(k, _)| k.as_str() != key)
                .map(|(k, v)| (k.clone(), remove_key(v, key)))
                .collect();
            Value::Object(filtered)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(|v| remove_key(v, key)).collect()),
        other => other.clone(),
    }
}
