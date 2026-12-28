use super::{get_context, get_span, names_one_of};

/// Whether the context names what the cited span defines.
fn match_identifiers(span: &str, context: &str, stop: &[&str]) -> bool {
    let lines = span.lines().map(str::to_owned).collect::<Vec<_>>();
    names_one_of(
        &super::super::defined::names(&lines, 1, lines.len()),
        context,
        stop,
    )
}

#[test]
fn test_single_line_context() -> Result<(), String> {
    let lines = vec!["pub fn Widget() {}".to_string()];
    let ctx = get_context(&lines, 1)?;
    assert_eq!(ctx, "pub fn Widget() {}");
    Ok(())
}

#[test]
fn test_first_line_window() -> Result<(), String> {
    let lines: Vec<String> = (1..=5).map(|i| format!("line {}", i)).collect();
    let ctx = get_context(&lines, 1)?;
    assert_eq!(ctx, "line 1 line 2 line 3 line 4 line 5");
    Ok(())
}

#[test]
fn test_middle_line_window() -> Result<(), String> {
    let lines: Vec<String> = (1..=10).map(|i| format!("line {}", i)).collect();
    let ctx = get_context(&lines, 5)?;
    assert_eq!(
        ctx,
        "line 2 line 3 line 4 line 5 line 6 line 7 line 8 line 9 line 10"
    );
    Ok(())
}

#[test]
fn test_last_line_window() -> Result<(), String> {
    let lines: Vec<String> = (1..=5).map(|i| format!("line {}", i)).collect();
    let ctx = get_context(&lines, 5)?;
    assert_eq!(ctx, "line 2 line 3 line 4 line 5");
    Ok(())
}

#[test]
fn test_context_zero_line() {
    let lines = vec!["line 1".to_string()];
    let result = get_context(&lines, 0);
    assert!(result.is_err());
}

#[test]
fn test_context_outside_line() {
    let lines = vec!["line 1".to_string()];
    let result = get_context(&lines, 2);
    assert!(result.is_err());
}

#[test]
fn test_span_valid() -> Result<(), String> {
    let lines = vec![
        "line 1".to_string(),
        "line 2".to_string(),
        "line 3".to_string(),
    ];
    let span = get_span(&lines, 1, 2)?;
    assert_eq!(span, "line 1\nline 2");
    Ok(())
}

#[test]
fn test_span_last_line() -> Result<(), String> {
    let lines = vec!["line 1".to_string(), "line 2".to_string()];
    let span = get_span(&lines, 2, 2)?;
    assert_eq!(span, "line 2");
    Ok(())
}

#[test]
fn test_span_zero_start() {
    let lines = vec!["line 1".to_string()];
    let result = get_span(&lines, 0, 1);
    assert!(result.is_err());
}

#[test]
fn test_span_reversed() {
    let lines = vec!["line 1".to_string(), "line 2".to_string()];
    let result = get_span(&lines, 2, 1);
    assert!(result.is_err());
}

#[test]
fn test_span_outside() {
    let lines = vec!["line 1".to_string()];
    let result = get_span(&lines, 1, 3);
    assert!(result.is_err());
}

#[test]
fn test_span_overflow() {
    let lines = vec!["line 1".to_string()];
    let result = get_span(&lines, 1, u64::MAX);
    assert!(result.is_err());
}

#[test]
fn test_match_identifiers_basic() {
    let span = "pub fn Widget() {}";
    let ctx = "// Widget from crates/a.rs:1";
    assert!(match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_case() {
    let span = "pub fn WIDGET() {}";
    let ctx = "// widget from crates/a.rs:1";
    assert!(match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_stop() {
    let span = "pub fn types() {}";
    let ctx = "// types from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &["types"]));
}

#[test]
fn test_match_identifiers_mirrored() {
    let span = "pub fn Foo() {}";
    let ctx = "// MirrorFoo from crates/a.rs:1";
    assert!(match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_underscore_component() {
    let span = "pub fn Foo() {}";
    let ctx = "// Foo_Bar from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_underscore_no_concatenation() {
    let span = "pub fn FooBar() {}";
    let ctx = "// Foo_Bar from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_numeric_prefix() {
    let span = "pub fn alpha() {}";
    let ctx = "// see 123alpha from crates/a.rs:1";
    assert!(match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_numeric_prefix_mismatch() {
    let span = "pub fn beta() {}";
    let ctx = "// see 123alpha from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_numeric_only_no_match() {
    let span = "123";
    let ctx = "123";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_mirror_underscore_order() {
    let span = "pub fn Foo() {}";
    let ctx = "// MirrorFoo_Bar from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_mirror_underscore_no_concatenation() {
    let span = "pub fn FooBar() {}";
    let ctx = "// MirrorFoo_Bar from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_mirror_underscore_no_match() {
    let span = "pub fn Baz() {}";
    let ctx = "// MirrorFoo_Bar from crates/a.rs:1";
    assert!(!match_identifiers(span, ctx, &[]));
}

#[test]
fn test_match_identifiers_short_token_casefold() {
    assert!(!match_identifiers("X", "Mirrorx", &[]));
}

#[test]
fn test_match_identifiers_short_underscore_full_token() {
    assert!(match_identifiers("X_Y", "Mirrorx_y", &[]));
}

#[test]
fn test_match_identifiers_stopped_span_component() {
    assert!(!match_identifiers("abc_types", "Mirrortypes", &["types"]));
}

#[test]
fn test_match_identifiers_positive_stop_full_token() {
    assert!(!match_identifiers("types", "Mirrortypes", &["types"]));
}
