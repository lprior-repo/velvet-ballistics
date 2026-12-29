use super::*;

#[test]
fn parse_validate_accepts_json_flag() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "validate",
        "workflow.yaml",
        "--emit",
        "yaml",
    ]));
    assert!(
        matches!(parsed, Ok(Command::Validate { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Validate { output, .. }) = parsed {
        assert_eq!(output, OutputFormat::Yaml);
    }
}

#[test]
fn parse_explain_accepts_yaml_flag() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "explain",
        "workflow.yaml",
        "--emit",
        "yaml",
    ]));
    assert!(
        matches!(parsed, Ok(Command::Explain { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Explain { output, .. }) = parsed {
        assert_eq!(output, OutputFormat::Yaml);
    }
}

#[test]
fn parse_compile_uses_artifact_emit_without_output_format() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "compile",
        "workflow.yaml",
        "--emit",
        "ir",
        "--out",
        "output.vbir",
    ]));
    assert!(
        matches!(parsed, Ok(Command::Compile { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Compile {
        workflow,
        emit,
        out,
        output,
    }) = parsed
    {
        assert_eq!(workflow, PathBuf::from("workflow.yaml"));
        assert_eq!(emit, EmitTarget::Ir);
        assert_eq!(out, PathBuf::from("output.vbir"));
        assert_eq!(output, OutputFormat::Text);
    }
}

#[test]
fn parse_compile_artifact_yaml_does_not_select_yaml_output() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "compile",
        "workflow.yaml",
        "--emit",
        "yaml",
        "--out",
        "workflow.out.yaml",
    ]));
    assert!(
        matches!(parsed, Ok(Command::Compile { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Compile { emit, output, .. }) = parsed {
        assert_eq!(emit, EmitTarget::Yaml);
        assert_eq!(output, OutputFormat::Text);
    }
}

#[test]
fn parse_compile_rejects_unknown_emit_target_with_exact_variant() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "compile",
        "workflow.yaml",
        "--emit",
        "wasm",
        "--out",
        "output.vbir",
    ]));

    assert!(
        matches!(parsed, Err(ParseError::UnknownEmitTarget(ref t)) if t == "wasm"),
        "expected UnknownEmitTarget(wasm), got {parsed:?}"
    );
}

#[test]
fn parse_compile_rejects_deferred_rust_emit_target() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "compile",
        "workflow.yaml",
        "--emit",
        "rust",
        "--out",
        "output.rs",
    ]));

    assert!(
        matches!(parsed, Err(ParseError::UnknownEmitTarget(ref t)) if t == "rust"),
        "expected UnknownEmitTarget(rust), got {parsed:?}"
    );
}

#[test]
fn parse_rejects_legacy_json_flags_everywhere() {
    for legacy in ["--json", "--jsonl"] {
        let parsed = parse_args(&args(&[
            "velvet-ballistics",
            "verify",
            "workflow.yaml",
            "--emit",
            "yaml",
            legacy,
        ]));
        assert!(
            matches!(parsed, Err(ParseError::InvalidArgument(ref message)) if message.contains(legacy)),
            "{legacy} must be rejected even with explicit --emit: {parsed:?}"
        );

        let fallback = parse_args(&args(&[
            "velvet-ballistics",
            "verify",
            "workflow.yaml",
            legacy,
        ]));
        assert!(
            matches!(fallback, Err(ParseError::InvalidArgument(ref message)) if message.contains(legacy)),
            "{legacy} alone must be rejected: {fallback:?}"
        );
    }
}

#[test]
fn compile_postcard_selects_only_the_artifact_even_on_parse_error() {
    let mut argv = args(&["vb", "compile", "flow.yaml", "--emit=postcard"]);
    assert_eq!(parse_args(&argv), Err(ParseError::MissingArgument("--out")));
    assert_eq!(
        crate::args::shared::parse_output_format(&argv),
        OutputFormat::Text
    );
    argv.push("--out=flow.bin".into());
    assert_eq!(
        parse_args(&argv),
        Ok(Command::Compile {
            workflow: PathBuf::from("flow.yaml"),
            emit: EmitTarget::Postcard,
            out: PathBuf::from("flow.bin"),
            output: OutputFormat::Text,
        })
    );
}

#[test]
fn legacy_flags_are_rejected_only_before_the_terminator() {
    for flag in ["--json", "--jsonl"] {
        assert!(matches!(
            parse_args(&args(&["vb", "validate", flag, "--", "flow.yaml"])),
            Err(ParseError::InvalidArgument(_))
        ));
        assert_eq!(
            parse_args(&args(&["vb", "validate", "--", flag])),
            Ok(Command::Validate {
                workflow: PathBuf::from(flag),
                output: OutputFormat::Text,
            })
        );
    }
}
