#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_core::diagnostic::{CODE_REGISTRY, Diagnostic, DiagnosticCode, Severity, SymbolicCode};
use vb_core::span::Span;

fn duplicate_key_code() -> Result<SymbolicCode, String> {
    SymbolicCode::from_static("DUPLICATE_KEY")
        .ok_or_else(|| "DUPLICATE_KEY must be registered".to_string())
}

#[test]
fn diagnostic_new_preserves_symbolic_numeric_invariant_for_all_registered_codes()
-> Result<(), String> {
    for entry in CODE_REGISTRY {
        let symbolic = SymbolicCode::from_static(entry.symbolic)
            .ok_or_else(|| format!("'{}' must be registered", entry.symbolic))?;
        let diagnostic = Diagnostic::new(
            symbolic,
            Box::<str>::from("test message"),
            Severity::Error,
            Span::ZERO,
            None,
        );
        check_assert_eq!(diagnostic.code, symbolic);
        check_assert_eq!(diagnostic.numeric_code, DiagnosticCode::new(entry.numeric));
        check_assert_eq!(diagnostic.message.as_ref(), "test message");
        check_assert_eq!(diagnostic.severity, Severity::Error);
        check_assert_eq!(diagnostic.span, Span::ZERO);

        let numeric = diagnostic.numeric_code;
        let symbolic_back = numeric.symbolic_code().ok_or_else(|| {
            format!(
                "symbolic_code() should return Some for 0x{:04X} ({})",
                entry.numeric, entry.symbolic
            )
        })?;

        let reconstructed = SymbolicCode::from_static(symbolic_back.as_str());
        check_condition!(
            reconstructed.is_some(),
            "from_static should work for result of symbolic_code() on 0x{:04X}",
            entry.numeric
        );
    }
    Ok(())
}

#[test]
fn diagnostic_new_never_panics_for_all_registered_codes() -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for entry in CODE_REGISTRY {
        if seen.contains(&entry.symbolic) {
            continue;
        }
        seen.push(entry.symbolic);
        let symbolic = SymbolicCode::from_static(entry.symbolic)
            .ok_or_else(|| format!("'{}' must be registered", entry.symbolic))?;
        let _diagnostic = Diagnostic::new(
            symbolic,
            Box::<str>::from("no-panic test"),
            Severity::Warning,
            Span::ZERO,
            None,
        );
    }
    check_condition!(
        !seen.is_empty(),
        "should iterate at least one symbolic code"
    );
    Ok(())
}

#[test]
fn diagnostic_new_preserves_severity() -> Result<(), String> {
    let code = duplicate_key_code()?;
    for (sev, name) in &[
        (Severity::Error, "Error"),
        (Severity::Warning, "Warning"),
        (Severity::Info, "Info"),
    ] {
        let diagnostic = Diagnostic::new(code, Box::<str>::from("test"), *sev, Span::ZERO, None);
        check_assert_eq!(
            diagnostic.severity,
            *sev,
            "severity should be {:?} for {name}",
            sev
        );
    }
    Ok(())
}

#[test]
fn diagnostic_new_preserves_message() -> Result<(), String> {
    let diagnostic = Diagnostic::new(
        duplicate_key_code()?,
        Box::<str>::from("custom diagnostic message"),
        Severity::Error,
        Span::ZERO,
        None,
    );
    check_assert_eq!(diagnostic.message.as_ref(), "custom diagnostic message");
    Ok(())
}

#[test]
fn diagnostic_new_preserves_span() -> Result<(), String> {
    let span = Span::new(10, 20);
    let diagnostic = Diagnostic::new(
        duplicate_key_code()?,
        Box::<str>::from("test"),
        Severity::Error,
        span,
        None,
    );
    check_assert_eq!(diagnostic.span, span);
    Ok(())
}

#[test]
fn diagnostic_identity_property_code_round_trip() -> Result<(), String> {
    for entry in CODE_REGISTRY {
        let symbolic = SymbolicCode::from_static(entry.symbolic)
            .ok_or_else(|| format!("'{}' must be registered", entry.symbolic))?;
        let diagnostic = Diagnostic::new(
            symbolic,
            Box::<str>::from("round-trip test"),
            Severity::Warning,
            Span::ZERO,
            None,
        );
        check_assert_eq!(
            diagnostic.numeric_code.code(),
            entry.numeric,
            "diagnostic.numeric_code.code() should match entry.numeric for '{}'",
            entry.symbolic
        );
    }
    Ok(())
}
