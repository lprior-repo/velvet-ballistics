use super::*;

#[test]
fn parse_run_accepts_db_for_journaled_mode() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "journaled",
        "--db",
        "journal-db",
    ]));

    assert!(
        matches!(parsed, Ok(Command::Run { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Run {
        workflow,
        input_bin,
        durability,
        db,
        ..
    }) = parsed
    {
        assert_eq!(workflow, PathBuf::from("workflow.yaml"));
        assert_eq!(input_bin, PathBuf::from("input.bin"));
        assert_eq!(durability, DurabilityMode::Journaled);
        assert_eq!(db, Some(PathBuf::from("journal-db")));
    }
}

#[test]
fn parse_retry_preserves_explicit_observed_step() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "retry",
        "42",
        "--step",
        "65535",
        "--db",
        "journal-db",
    ]));

    assert!(
        matches!(
            parsed,
            Ok(Command::Retry {
                step: Some(u16::MAX),
                ..
            })
        ),
        "unexpected parse result: {parsed:?}"
    );
}

#[test]
fn parse_retry_accepts_from_start() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "retry",
        "42",
        "--step",
        "3",
        "--from-start",
        "--db",
        "journal-db",
    ]));
    assert!(matches!(
        parsed,
        Ok(Command::Retry {
            from_start: true,
            ..
        })
    ));
}

#[test]
fn parse_retry_without_step_selects_observed_failure() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "retry",
        "42",
        "--db",
        "journal-db",
    ]));

    assert!(
        matches!(
            parsed,
            Ok(Command::Retry {
                step: None,
                from_start: false,
                ..
            })
        ),
        "unexpected parse result: {parsed:?}"
    );
}

#[test]
fn parse_retry_rejects_step_overflow() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "retry",
        "42",
        "--step",
        "65536",
        "--db",
        "journal-db",
    ]));

    assert!(
        matches!(parsed, Err(ParseError::InvalidStep(ref step)) if step == "65536"),
        "unexpected parse result: {parsed:?}"
    );
}

#[test]
fn parse_run_compiled_requires_db_for_strict_mode() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run-compiled",
        "workflow.vbir",
        "--input-bin",
        "input.bin",
        "--durability",
        "strict",
    ]));

    assert!(
        matches!(parsed, Err(ParseError::MissingArgument("--db"))),
        "unexpected parse result: {parsed:?}"
    );
}

#[test]
fn parse_run_none_mode_keeps_db_optional() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "none",
    ]));

    assert!(
        matches!(parsed, Ok(Command::Run { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Run { durability, db, .. }) = parsed {
        assert_eq!(durability, DurabilityMode::None);
        assert_eq!(db, None);
    }
}

#[test]
fn parse_run_without_step_flags_produces_none_step() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "none",
    ]));
    assert!(
        matches!(parsed, Ok(Command::Run { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Run { step, .. }) = parsed {
        assert!(step.is_none());
    }
}

#[test]
fn parse_run_step_requires_step_input() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "none",
        "--step",
        "0",
    ]));
    assert!(
        matches!(parsed, Err(ParseError::MissingArgument("--step-input"))),
        "unexpected parse result: {parsed:?}"
    );
}

#[test]
fn parse_run_with_step_flags() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "none",
        "--step",
        "3",
        "--step-input",
        "step-data.bin",
    ]));
    assert!(
        matches!(parsed, Ok(Command::Run { .. })),
        "unexpected parse result: {parsed:?}"
    );
    if let Ok(Command::Run {
        step: Some(target), ..
    }) = parsed
    {
        assert_eq!(target.step_id, 3);
        assert_eq!(target.step_input, PathBuf::from("step-data.bin"));
    }
}

#[test]
fn parse_run_rejects_non_numeric_step_with_invalid_step() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "none",
        "--step",
        "abc",
        "--step-input",
        "step-data.bin",
    ]));
    assert!(
        matches!(parsed, Err(ParseError::InvalidStep(ref step)) if step == "abc"),
        "expected InvalidStep(abc), got {parsed:?}"
    );
}

#[test]
fn parse_run_rejects_unknown_durability_with_exact_variant() {
    let parsed = parse_args(&args(&[
        "velvet-ballistics",
        "run",
        "workflow.yaml",
        "--input-bin",
        "input.bin",
        "--durability",
        "ephemeral",
    ]));

    assert!(
        matches!(parsed, Err(ParseError::UnknownDurability(ref m)) if m == "ephemeral"),
        "expected UnknownDurability(ephemeral), got {parsed:?}"
    );
}
