use super::*;

#[test]
fn double_dash_terminator_treats_following_tokens_as_positionals() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "validate",
        "--",
        "-weird.yaml",
    ]));
    assert_eq!(
        parsed,
        Ok(Command::Validate {
            workflow: PathBuf::from("-weird.yaml"),
            output: OutputFormat::Text,
        })
    );

    let help_literal = parse_args(&args(&["velvet-ballistics", "validate", "--", "--help"]));
    assert_eq!(
        help_literal,
        Ok(Command::Validate {
            workflow: PathBuf::from("--help"),
            output: OutputFormat::Text,
        })
    );

    let diff_literal = parse_args(&args(&[
        "velvet-ballistics",
        "diff",
        "--against",
        "old.yaml",
        "--",
        "--json",
    ]));
    assert_eq!(
        diff_literal,
        Ok(Command::WorkflowDiff {
            workflow: PathBuf::from("--json"),
            against: Some(PathBuf::from("old.yaml")),
            db: None,
            output: OutputFormat::Text,
        })
    );

    let trace_dash = parse_args(&args(&[
        "velvet-ballistics",
        "trace",
        "--db",
        "journal-db",
        "--",
        "-run-7",
    ]));
    assert!(matches!(
        trace_dash,
        Ok(Command::Trace { ref run_id, .. }) if run_id == "-run-7"
    ));

    let action_dash = parse_args(&args(&[
        "velvet-ballistics",
        "action",
        "inspect",
        "--",
        "-weird",
    ]));
    assert!(matches!(
        action_dash,
        Ok(Command::ActionInspect { ref action_name, .. }) if action_name == "-weird"
    ));
}

#[test]
fn rejects_empty_positionals_nul_bytes_and_empty_deliver() {
    assert!(matches!(
        parse_args(&args(&["velvet-ballistics", "validate", ""])),
        Err(ParseError::InvalidArgument(_))
    ));
    assert!(matches!(
        parse_args(&args(&["velvet-ballistics", "inspect", "", "--db", "s"])),
        Err(ParseError::InvalidArgument(_))
    ));
    assert!(matches!(
        parse_args(&args(&["velvet-ballistics", "validate", "bad\0.yaml"])),
        Err(ParseError::InvalidArgument(_))
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "agent-context",
            "--deliver",
            ""
        ])),
        Err(ParseError::InvalidAgentContextArgument(_))
    ));
    assert!(matches!(
        parse_args(&args(&["velvet-ballistics", "agent-context", "--deliver="])),
        Err(ParseError::InvalidAgentContextArgument(_))
    ));
    assert_eq!(
        parse_args(&args(&[
            "velvet-ballistics",
            "agent-context",
            "--deliver=stdout",
        ])),
        Ok(Command::AgentContext {
            deliver: Some(String::from("stdout")),
        })
    );
}

#[test]
fn events_rejects_negative_limit() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "events",
        "7",
        "--db",
        "s",
        "--limit",
        "-1",
    ]));
    assert!(matches!(
        parsed,
        Err(ParseError::InvalidStatusArgument(ref msg)) if msg.contains("non-negative")
    ));
}

#[test]
fn run_rejects_orphan_step_input_without_step() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "none",
        "--step-input",
        "step.bin",
    ]));
    assert_eq!(parsed, Err(ParseError::MissingArgument("--step")));
}

#[test]
fn bespoke_parsers_reject_duplicate_value_flags() {
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "status",
            "--emit",
            "text",
            "--emit",
            "yaml",
        ])),
        Err(ParseError::InvalidStatusArgument(ref msg)) if msg.contains("duplicate")
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "status",
            "--active-runs",
            "1",
            "--active-runs",
            "2",
        ])),
        Err(ParseError::InvalidStatusArgument(ref msg)) if msg.contains("duplicate")
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "system",
            "status",
            "--profile",
            "full",
            "--profile",
            "standard",
        ])),
        Err(ParseError::InvalidSystemStatusArgument(ref msg)) if msg.contains("duplicate")
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "system",
            "status",
            "--emit",
            "text",
            "--emit",
            "yaml",
        ])),
        Err(ParseError::InvalidSystemStatusArgument(ref msg)) if msg.contains("duplicate")
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "action",
            "list",
            "--emit",
            "yaml",
            "--emit",
            "text",
        ])),
        Err(ParseError::InvalidActionListArgument(ref msg)) if msg.contains("duplicate")
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "action",
            "inspect",
            "foo",
            "--registry",
            "empty",
            "--registry",
            "registered",
        ])),
        Err(ParseError::InvalidActionInspectArgument(ref msg)) if msg.contains("duplicate")
    ));
}

#[test]
fn missing_values_before_next_flag_report_missing_argument() {
    assert_eq!(
        parse_args(&args(&[
            "velvet-ballistics",
            "status",
            "--emit",
            "--active-runs",
            "1",
        ])),
        Err(ParseError::MissingArgument("--emit"))
    );
    assert_eq!(
        parse_args(&args(&[
            "velvet-ballistics",
            "action",
            "list",
            "--emit",
            "--registry",
            "empty",
        ])),
        Err(ParseError::MissingArgument("--emit"))
    );
    assert_eq!(
        parse_args(&args(&[
            "velvet-ballistics",
            "action",
            "inspect",
            "--emit",
            "yaml",
        ])),
        Err(ParseError::MissingArgument("action_name"))
    );
}

#[test]
fn rejects_control_characters_in_run_id_and_action_name() {
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "inspect",
            "run\x1b[31m",
            "--db",
            "s",
        ])),
        Err(ParseError::InvalidArgument(_))
    ));
    assert!(matches!(
        parse_args(&args(&[
            "velvet-ballistics",
            "action",
            "inspect",
            "act\x1b[31m",
        ])),
        Err(ParseError::InvalidActionName(_))
    ));
}

#[test]
fn trace_accepts_flags_before_run_id_and_attached_values() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "trace",
        "--db=journal-db",
        "--limit=5",
        "7",
    ]));
    assert!(matches!(
        parsed,
        Ok(Command::Trace {
            ref run_id,
            ref db,
            ref filters,
            ..
        }) if run_id == "7" && db == &PathBuf::from("journal-db") && filters.limit == Some(5)
    ));
}

#[test]
fn unknown_flag_errors_strip_attached_secret_values() {
    let cases: &[&[&str]] = &[
        &[
            "velvet-ballistics",
            "validate",
            "w.yaml",
            "--api-key=secret-123",
        ],
        &["velvet-ballistics", "agent-context", "--token=secret-123"],
        &["velvet-ballistics", "status", "--token=secret-123"],
        &[
            "velvet-ballistics",
            "system",
            "status",
            "--token=secret-123",
        ],
        &[
            "velvet-ballistics",
            "trace",
            "7",
            "--db",
            "s",
            "--token=secret-123",
        ],
        &["velvet-ballistics", "action", "list", "--token=secret-123"],
    ];
    for argv in cases {
        let result = parse_args(&args(argv));
        assert!(result.is_err(), "expected error for {argv:?}");
        if let Err(err) = result {
            let rendered = err.to_string();
            assert!(
                !rendered.contains("secret-123"),
                "error leaked attached flag value: {rendered}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn non_utf8_subcommand_and_flag_value_report_utf8_error() {
    use std::os::unix::ffi::OsStringExt;

    let bad = OsString::from_vec(vec![0xff]);
    let sub_err = parse_args(&[OsString::from("velvet-ballistics"), bad.clone()]);
    assert!(matches!(sub_err, Err(ParseError::InvalidArgument(_))));

    let val_err = parse_args(&[
        OsString::from("velvet-ballistics"),
        OsString::from("inspect"),
        OsString::from("7"),
        OsString::from("--db"),
        bad,
    ]);
    assert!(matches!(val_err, Err(ParseError::InvalidArgument(_))));
}
