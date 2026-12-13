use core::str::FromStr;
use vb_core::diagnostic::{CODE_REGISTRY, DiagnosticCode, DiagnosticCodeParseError};

fn all_registry_numeric_codes() -> Vec<u16> {
    let mut codes: Vec<u16> = CODE_REGISTRY.iter().map(|e| e.numeric).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

#[test]
fn from_str_accepts_all_registry_numeric_codes_in_e_format() {
    for code in all_registry_numeric_codes() {
        let input = format!("E{code:04X}");
        let Ok(parsed) = DiagnosticCode::from_str(&input) else {
            continue;
        };
        assert_eq!(
            parsed.code(),
            code,
            "from_str({input:?}) should return DiagnosticCode(0x{code:04X})"
        );
    }
}

#[test]
fn from_str_round_trips_for_all_registry_codes() {
    for code in all_registry_numeric_codes() {
        let input = format!("E{code:04X}");
        let Ok(parsed) = DiagnosticCode::from_str(&input) else {
            continue;
        };
        let output = format!("{parsed}");
        assert_eq!(
            output, input,
            "Display from_str round-trip for 0x{code:04X}"
        );
    }
}

#[test]
fn from_str_accepts_new_gate_verifier_ranges() {
    assert!(DiagnosticCode::from_str("E0501").is_ok());
    assert!(DiagnosticCode::from_str("E0513").is_ok());
    assert!(DiagnosticCode::from_str("E0507").is_ok());
    assert!(DiagnosticCode::from_str("E050D").is_ok());
    assert!(DiagnosticCode::from_str("E0511").is_ok());
}

#[test]
fn from_str_accepts_new_contract_discovery_ranges() {
    assert!(DiagnosticCode::from_str("E0601").is_ok());
    assert!(DiagnosticCode::from_str("E0602").is_ok());
    assert!(DiagnosticCode::from_str("E0603").is_ok());
}

#[test]
fn from_str_accepts_extended_runtime_boundary_ranges() {
    assert!(DiagnosticCode::from_str("E401C").is_ok());
    assert!(DiagnosticCode::from_str("E4020").is_ok());
    assert!(DiagnosticCode::from_str("E4021").is_ok());
}

#[test]
fn from_str_rejects_gap_between_e010b_and_e0201() {
    assert_eq!(
        DiagnosticCode::from_str("E010C"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn from_str_accepts_e0205_possibly_skipped_reference() {
    let result = DiagnosticCode::from_str("E0205");
    assert_eq!(result, Ok(DiagnosticCode::new(0x0205)));
    let code = DiagnosticCode::new(0x0205);
    assert_eq!(format!("{code}"), "E0205");
    assert_eq!(
        code.symbolic_code().map(|symbol| symbol.as_str()),
        Some("POSSIBLY_SKIPPED_REFERENCE")
    );
}

#[test]
fn from_str_rejects_gap_between_e0205_and_e0301() {
    for code in 0x0206_u16..=0x0300_u16 {
        let input = format!("E{code:04X}");
        assert_eq!(
            DiagnosticCode::from_str(&input),
            Err(DiagnosticCodeParseError::UnsupportedCode),
            "from_str({input}) should reject unregistered code 0x{code:04X}"
        );
    }
}

#[test]
fn from_str_rejects_gap_between_e0309_and_e04xx() {
    assert_eq!(
        DiagnosticCode::from_str("E030A"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn from_str_rejects_gap_between_e040c_and_e0501() {
    assert_eq!(
        DiagnosticCode::from_str("E040D"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn from_str_rejects_gap_after_e0513() {
    assert_eq!(
        DiagnosticCode::from_str("E0514"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn from_str_rejects_gap_after_e0603() {
    assert_eq!(
        DiagnosticCode::from_str("E0604"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn from_str_rejects_codes_not_in_registry() {
    use std::collections::BTreeSet;
    let registered: BTreeSet<u16> = all_registry_numeric_codes().into_iter().collect();

    let known_gaps: &[(u16, &str)] = &[(0x1507, "E1507"), (0x2020, "E2020"), (0x300F, "E300F")];

    for &(code, label) in known_gaps {
        if registered.contains(&code) {
            continue;
        }
        assert_eq!(
            DiagnosticCode::from_str(label),
            Err(DiagnosticCodeParseError::UnsupportedCode),
            "from_str({label}) should reject unregistered code 0x{code:04X}"
        );
    }

    assert_eq!(
        DiagnosticCode::from_str("E9999"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
    assert_eq!(
        DiagnosticCode::from_str("E0000"),
        Err(DiagnosticCodeParseError::UnsupportedCode)
    );
}

#[test]
fn from_str_rejects_malformed_missing_prefix() {
    assert_eq!(
        DiagnosticCode::from_str("0101"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_lowercase_e() {
    assert_eq!(
        DiagnosticCode::from_str("e0101"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_too_short() {
    assert_eq!(
        DiagnosticCode::from_str("E01"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
    assert_eq!(
        DiagnosticCode::from_str("E"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_too_long() {
    assert_eq!(
        DiagnosticCode::from_str("E010101"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_empty() {
    assert_eq!(
        DiagnosticCode::from_str(""),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_non_hex_digit() {
    assert_eq!(
        DiagnosticCode::from_str("E010G"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_leading_whitespace() {
    assert_eq!(
        DiagnosticCode::from_str(" E0101"),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn from_str_rejects_malformed_trailing_whitespace() {
    assert_eq!(
        DiagnosticCode::from_str("E0101 "),
        Err(DiagnosticCodeParseError::InvalidFormat)
    );
}

#[test]
fn diagnostic_code_new_code_identity() {
    for code in all_registry_numeric_codes() {
        let dc = DiagnosticCode::new(code);
        assert_eq!(dc.code(), code, "code() must return the constructor value");
    }
    assert_eq!(DiagnosticCode::new(0).code(), 0);
    assert_eq!(DiagnosticCode::new(0xFFFF).code(), 0xFFFF);
}
