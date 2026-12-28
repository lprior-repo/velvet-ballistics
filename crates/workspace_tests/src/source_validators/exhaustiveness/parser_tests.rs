use super::*;

#[test]
fn legacy_control_whitespace_does_not_hide_enum_variants() -> Result<(), String> {
    for blank in ["\u{1c}", "\u{1d}", "\u{1e}", "\u{1f}"] {
        let body = format!("First,\n{blank}Second,\n");
        velvet_ballistics_workspace_tests::try_assert_eq!(
            extract_enum_variants(&body)?,
            vec!["First".to_string(), "Second".to_string()],
            "blank={blank:?}"
        )?;
    }
    Ok(())
}

#[test]
fn legacy_line_separators_do_not_hide_enum_variants() -> Result<(), String> {
    for separator in [
        "\n", "\r", "\r\n", "\u{b}", "\u{c}", "\u{1c}", "\u{1d}", "\u{1e}", "\u{85}", "\u{2028}",
        "\u{2029}",
    ] {
        let body = format!("First,{separator}Second,");
        velvet_ballistics_workspace_tests::try_assert_eq!(
            extract_enum_variants(&body)?,
            vec!["First".to_string(), "Second".to_string()],
            "separator={separator:?}"
        )?;
    }
    Ok(())
}

#[test]
fn strip_line_comments() -> Result<(), String> {
    let input = "let x = 1; // comment";
    let result = strip_comments(input)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(result, "let x = 1; ")?;
    Ok(())
}

#[test]
fn strip_block_comments() -> Result<(), String> {
    let input = "let x = 1; /* block */ let y = 2;";
    let result = strip_comments(input)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(result, "let x = 1;  let y = 2;")?;
    Ok(())
}

#[test]
fn test_extract_enum_body() -> Result<(), String> {
    let text = "pub enum TestError { VariantOne, VariantTwo }";
    let body = extract_enum_body(text, "TestError")?.ok_or_else(|| "enum not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("VariantOne"))?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("VariantTwo"))?;
    Ok(())
}

#[test]
fn extract_variants_from_body() -> Result<(), String> {
    let body = "VariantOne,\n    VariantTwo,\n    VariantThree\n";
    let variants = extract_enum_variants(body)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(variants.len(), 3)?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"VariantOne".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"VariantTwo".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"VariantThree".to_owned()))?;
    Ok(())
}

#[test]
fn find_mentioned_variants_in_body() -> Result<(), String> {
    let body = "match err { Test::VarOne => {}, Test::VarTwo => {} }";
    let mentioned = find_mentioned_variants(body, "Test")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(mentioned.len(), 2)?;
    velvet_ballistics_workspace_tests::ensure!(mentioned.contains(&"VarOne".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(mentioned.contains(&"VarTwo".to_owned()))?;
    Ok(())
}

#[test]
fn graceful_wildcard_empty_braces() -> Result<(), String> {
    velvet_ballistics_workspace_tests::ensure!(has_graceful_wildcard("match x { _ => {} }")?)?;
    Ok(())
}

#[test]
fn graceful_wildcard_ok_empty_tuple() -> Result<(), String> {
    velvet_ballistics_workspace_tests::ensure!(has_graceful_wildcard("match x { _ => Ok(()) }")?)?;
    Ok(())
}

#[test]
fn graceful_wildcard_empty_tuple() -> Result<(), String> {
    velvet_ballistics_workspace_tests::ensure!(has_graceful_wildcard("match x { _ => () }")?)?;
    Ok(())
}

#[test]
fn no_graceful_wildcard() -> Result<(), String> {
    velvet_ballistics_workspace_tests::ensure!(!has_graceful_wildcard(
        "match x { A => {}, B => {} }"
    )?)?;
    Ok(())
}

#[test]
fn extract_enum_variants_with_data() -> Result<(), String> {
    let body = "A,\n    B { x: u32, y: String },\n    C(u8),\n    D,\n";
    let variants = extract_enum_variants(body)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(variants.len(), 4)?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"A".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"B".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"C".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"D".to_owned()))?;
    Ok(())
}

#[test]
fn attributed_struct_variant_fields_not_reported() -> Result<(), String> {
    let body = "#[error(\"full\")]\nFull,\n#[error(\"size mismatch\")]\nSizeMismatch { expected: EventSeq, actual: RunId },\n#[error(\"version error\")]\nVersionError(u16),\n";
    let variants = extract_enum_variants(body)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(variants.len(), 3)?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"Full".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"SizeMismatch".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"VersionError".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(!variants.contains(&"EventSeq".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(!variants.contains(&"RunId".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(!variants.contains(&"u16".to_owned()))?;
    Ok(())
}

#[test]
fn nested_braces_in_enum_body() -> Result<(), String> {
    let text = "pub enum TestError { VariantOne, VariantTwo { data: String } }";
    let body = extract_enum_body(text, "TestError")?.ok_or_else(|| "enum not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("VariantOne"))?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("VariantTwo"))?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("data: String"))?;
    Ok(())
}

#[test]
fn nested_braces_in_function_body() -> Result<(), String> {
    let text = "fn foo() { if true { return; } else { panic!(); } }";
    let body =
        extract_function_body(text, "foo")?.ok_or_else(|| "function not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("if true"))?;
    velvet_ballistics_workspace_tests::ensure!(
        body.split_whitespace()
            .any(|token| token.strip_suffix(';') == Some("return"))
    )?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("panic!();"))?;
    Ok(())
}

#[test]
fn missing_closing_brace_error() {
    let text = "pub enum TestError { VariantOne";
    let result = extract_enum_body(text, "TestError");
    assert!(result.is_err());
}

#[test]
fn no_opening_brace_error() -> Result<(), String> {
    let text = "pub enum TestError VariantOne";
    let result = extract_enum_body(text, "TestError");
    velvet_ballistics_workspace_tests::ensure!(result.is_ok())?;
    let body = result?;
    velvet_ballistics_workspace_tests::ensure!(body.is_none())?;
    Ok(())
}

#[test]
fn generic_function_name() -> Result<(), String> {
    let text = "fn process<T>(x: T) { let y = x; }";
    let body =
        extract_function_body(text, "process")?.ok_or_else(|| "function not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("let y"))?;
    Ok(())
}

#[test]
fn legacy_generic_spacing_rejected() -> Result<(), String> {
    let text = "fn process<T> (x: T) { let y = x; }";
    let body = extract_function_body(text, "process")?;
    velvet_ballistics_workspace_tests::ensure!(
        body.is_none(),
        "generic with space before paren must be rejected"
    )?;

    let text2 = "fn process<T>(x: T) { let y = x; }";
    let body2 =
        extract_function_body(text2, "process")?.ok_or_else(|| "function not found".to_owned())?;
    velvet_ballistics_workspace_tests::try_assert_eq!(body2, " let y = x; ")?;
    Ok(())
}

#[test]
fn similarly_prefixed_wrong_function_name() -> Result<(), String> {
    let text = "fn process(x) { let y = x; }\nfn process_all(xs) { }";
    let body =
        extract_function_body(text, "process")?.ok_or_else(|| "function not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("let y"))?;
    velvet_ballistics_workspace_tests::ensure!(!body.contains("xs"))?;
    Ok(())
}

#[test]
fn only_prefixed_name_when_requesting_base() -> Result<(), String> {
    let text = "fn process_all(xs) { }";
    let body = extract_function_body(text, "process")?;
    velvet_ballistics_workspace_tests::ensure!(body.is_none())?;
    Ok(())
}

#[test]
fn notfn_wrong_prefix_when_requesting_fn() -> Result<(), String> {
    let text = "notfn foo() { }";
    let body = extract_function_body(text, "foo")?;
    velvet_ballistics_workspace_tests::ensure!(body.is_none())?;
    Ok(())
}

#[test]
fn unicode_in_enum_body() -> Result<(), String> {
    let text = "pub enum TestError { VariantOne /* café */ }";
    let body = extract_enum_body(text, "TestError")?.ok_or_else(|| "enum not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("VariantOne"))?;
    Ok(())
}

#[test]
fn unicode_in_function_body() -> Result<(), String> {
    let text = "fn foo() { let msg = \"hello 🌍\"; }";
    let body =
        extract_function_body(text, "foo")?.ok_or_else(|| "function not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("hello"))?;
    Ok(())
}

#[test]
fn unicode_before_enum() -> Result<(), String> {
    let text = "// café\npub enum TestError { VariantOne }";
    let body = extract_enum_body(text, "TestError")?.ok_or_else(|| "enum not found".to_owned())?;
    velvet_ballistics_workspace_tests::ensure!(body.contains("VariantOne"))?;
    Ok(())
}

#[test]
fn brace_step_depth_overflow() {
    let result = brace_step(u32::MAX, (0, '{'));
    assert!(matches!(result, ControlFlow::Break(Err(_))));
}

#[test]
fn brace_step_depth_underflow() {
    let result = brace_step(0, (0, '}'));
    assert!(matches!(result, ControlFlow::Break(Err(_))));
}

#[test]
fn brace_step_valid_depth_change() {
    let result = brace_step(5, (0, '{'));
    assert!(matches!(result, ControlFlow::Continue(6)));

    let result = brace_step(6, (0, '}'));
    assert!(matches!(result, ControlFlow::Continue(5)));

    let result = brace_step(5, (0, 'a'));
    assert!(matches!(result, ControlFlow::Continue(5)));
}

#[test]
fn duplicate_enum_variant_names_deduplicated() -> Result<(), String> {
    let body = "Full,\n    Full,\n    Disconnected,\n    Disconnected,\n    Timeout\n";
    let variants = extract_enum_variants(body)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(variants.len(), 3)?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"Full".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"Disconnected".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"Timeout".to_owned()))?;
    Ok(())
}

#[test]
fn exact_nested_enum_body_extraction() -> Result<(), String> {
    let text = "pub enum TestError { VariantOne, VariantTwo { data: String } } trailing";
    let body = extract_enum_body(text, "TestError")?.ok_or_else(|| "enum not found".to_owned())?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        body,
        " VariantOne, VariantTwo { data: String } "
    )?;
    Ok(())
}

#[test]
fn exact_nested_function_body_extraction() -> Result<(), String> {
    let text = "fn foo() { if true { return; } else { panic!(); } } trailing";
    let body =
        extract_function_body(text, "foo")?.ok_or_else(|| "function not found".to_owned())?;
    let expected = text
        .strip_prefix("fn foo() {")
        .and_then(|s| s.strip_suffix("} trailing"))
        .ok_or("invalid parser fixture")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(body, expected)?;
    Ok(())
}

#[test]
fn multiline_struct_field_variant_extraction() -> Result<(), String> {
    let body = "#[error(\"size mismatch\")]\n\
SizeMismatch {\n\
expected: EventSeq,\n\
actual: RunId,\n\
},\n\
#[error(\"version\")]\n\
VersionError(u16),\n";
    let variants = extract_enum_variants(body)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(variants.len(), 2)?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"SizeMismatch".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(variants.contains(&"VersionError".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(!variants.contains(&"EventSeq".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(!variants.contains(&"RunId".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(!variants.contains(&"u16".to_owned()))?;
    Ok(())
}

#[test]
fn find_mentioned_variants_deduplicates_repeated_mentions() -> Result<(), String> {
    let body = "match err { Test::VarOne => {}, Test::VarTwo => {}, Test::VarOne => {}, Test::VarThree => {}, Test::VarTwo => {} }";
    let mentioned = find_mentioned_variants(body, "Test")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(mentioned.len(), 3)?;
    velvet_ballistics_workspace_tests::ensure!(mentioned.contains(&"VarOne".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(mentioned.contains(&"VarTwo".to_owned()))?;
    velvet_ballistics_workspace_tests::ensure!(mentioned.contains(&"VarThree".to_owned()))?;
    Ok(())
}

#[test]
fn variants_with_discriminants_and_several_on_a_line_are_all_read() -> Result<(), String> {
    let variants =
        extract_enum_variants("Full = 3, Empty,\n#[error(\"x, Y\")] Late(u8), Torn { at: u8 }")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(variants, ["Full", "Empty", "Late", "Torn"])?;
    Ok(())
}

#[test]
fn text_that_is_not_an_enum_body_is_an_error() {
    assert!(extract_enum_variants("Full, => Empty").is_err());
}

#[test]
fn every_wildcard_that_lets_an_error_pass_is_graceful() -> Result<(), String> {
    for arm in [
        "_ => true",
        "_ => return,",
        "_ => { log(); }",
        "other => drop(other)",
        "_ if ready() => {}",
        "_ => { count_failures(); Ok(()) }",
        "_ => { note(false); true }",
        "_ => { expect(\"Err(\"); Ok(()) }",
    ] {
        let body = format!("match error {{ E::A => check(), {arm} }}");
        velvet_ballistics_workspace_tests::ensure!(has_graceful_wildcard(&body)?, "{arm}")?;
    }
    velvet_ballistics_workspace_tests::ensure!(has_graceful_wildcard(
        "matches!(error, E::A | _)"
    )?)?;
    for arm in [
        "_ => std::process::abort(),",
        "_ => false",
        "_ => Err(TestCaseError::fail(\"x\"))",
        "_ => { log(); return Err(E::Unknown); }",
        "_ => { log(); Err(E::Unknown) }",
    ] {
        let body = format!("match error {{ E::A => check(), {arm} }}");
        velvet_ballistics_workspace_tests::ensure!(!has_graceful_wildcard(&body)?, "{arm}")?;
    }
    Ok(())
}

#[test]
fn a_variant_named_only_in_a_string_is_not_checked() -> Result<(), String> {
    let body = r#"match error { E::Full => note("E::Late \" E::Torn"), _ => false }"#;
    velvet_ballistics_workspace_tests::try_assert_eq!(find_mentioned_variants(body, "E")?, ["Full"])
}

#[test]
fn an_oracle_that_ends_before_its_match_lets_every_error_pass() -> Result<(), String> {
    for start in [
        "if true { return true; }",
        "if false { check(); }",
        "if quick() { return Ok(()); }",
        "return true;",
    ] {
        let body = format!("{start} match error {{ E::A => check(), E::B => false }}");
        velvet_ballistics_workspace_tests::ensure!(has_graceful_wildcard(&body)?, "{start}")?;
    }
    let body = "if wrong { return Err(E); } match error { E::A => check(), E::B => false }";
    velvet_ballistics_workspace_tests::ensure!(!has_graceful_wildcard(body)?)
}
