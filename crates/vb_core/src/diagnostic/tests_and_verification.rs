#[cfg(test)]
mod tests {
    use crate::diagnostic::{
        CODE_REGISTRY, CodeCategory, Diagnostic, DiagnosticCode, DiagnosticCodeParseError,
        Severity, SymbolicCode, is_supported_code, numeric_to_symbolic, symbolic_to_numeric,
    };
    use crate::span::Span;
    use core::str::FromStr;

    #[test]
    fn category_labels_distinguish_boundary_and_core_failures() {
        assert_eq!(CodeCategory::Ipc.name(), "IPC");
        assert_eq!(CodeCategory::Runtime.name(), "RUNTIME");
        assert_eq!(CodeCategory::RuntimeBoundary.name(), "RUNTIME_BOUNDARY");
        assert_eq!(CodeCategory::WorkflowIr.name(), "WORKFLOW_IR");
    }

    #[test]
    fn diagnostic_code_preserves_packed_value() {
        let code = DiagnosticCode::new(0x0101);

        assert_eq!(code.code(), 0x0101);
        assert_eq!(code.to_string(), "E0101");
    }

    #[test]
    fn diagnostic_code_parses_supported_ranges() {
        assert_eq!(
            DiagnosticCode::from_str("E0101"),
            Ok(DiagnosticCode::new(0x0101))
        );
        assert_eq!(
            DiagnosticCode::from_str("E010B"),
            Ok(DiagnosticCode::new(0x010B))
        );
        assert_eq!(
            DiagnosticCode::from_str("E0409"),
            Ok(DiagnosticCode::new(0x0409))
        );
        assert_eq!(
            DiagnosticCode::from_str("E040C"),
            Ok(DiagnosticCode::new(0x040C))
        );
        assert_eq!(
            DiagnosticCode::from_str("E1315"),
            Ok(DiagnosticCode::new(0x1315))
        );
        assert_eq!(
            DiagnosticCode::from_str("E4015"),
            Ok(DiagnosticCode::new(0x4015))
        );
        assert_eq!(
            DiagnosticCode::from_str("E3020"),
            Ok(DiagnosticCode::new(0x3020))
        );
        assert_eq!(
            DiagnosticCode::from_str("E0501"),
            Ok(DiagnosticCode::new(0x0501))
        );
        assert_eq!(
            DiagnosticCode::from_str("E0601"),
            Ok(DiagnosticCode::new(0x0601))
        );
        assert_eq!(
            DiagnosticCode::from_str("E4020"),
            Ok(DiagnosticCode::new(0x4020))
        );
    }

    #[test]
    fn diagnostic_code_rejects_malformed_or_unsupported_input() {
        assert_eq!(
            DiagnosticCode::from_str("0101"),
            Err(DiagnosticCodeParseError::InvalidFormat)
        );
        assert_eq!(
            DiagnosticCode::from_str("E010C"),
            Err(DiagnosticCodeParseError::UnsupportedCode)
        );
        assert_eq!(
            DiagnosticCode::from_str("E0410"),
            Err(DiagnosticCodeParseError::UnsupportedCode)
        );
    }

    #[test]
    fn symbolic_code_from_static_known_code() {
        let code = SymbolicCode::from_static("DUPLICATE_KEY");
        assert_eq!(code.map(SymbolicCode::as_str), Some("DUPLICATE_KEY"));
    }

    #[test]
    fn symbolic_code_from_static_unknown_code() {
        let code = SymbolicCode::from_static("BOGUS_CODE");
        assert!(code.is_none());
    }

    #[test]
    fn symbolic_code_numeric_code_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let code = SymbolicCode::from_static("DUPLICATE_KEY")
            .ok_or("DUPLICATE_KEY should be registered")?;
        check_assert_eq!(code.numeric_code(), Some(0x0101));
        check_assert_eq!(code.as_diagnostic_code(), Some(DiagnosticCode::new(0x0101)));
        Ok(())
    }

    #[test]
    fn symbolic_code_display_is_name_not_hex() -> Result<(), Box<dyn std::error::Error>> {
        let code = SymbolicCode::from_static("DUPLICATE_KEY")
            .ok_or("DUPLICATE_KEY should be registered")?;
        check_assert_eq!(code.to_string(), "DUPLICATE_KEY");
        Ok(())
    }

    #[test]
    fn symbolic_code_is_copy() -> Result<(), Box<dyn std::error::Error>> {
        let a = SymbolicCode::from_static("TYPE_MISMATCH")
            .ok_or("TYPE_MISMATCH should be registered")?;
        let b = a;
        check_assert_eq!(a, b);
        check_assert_eq!(a.as_str(), "TYPE_MISMATCH");
        check_assert_eq!(b.as_str(), "TYPE_MISMATCH");
        Ok(())
    }

    #[test]
    fn symbolic_code_category() -> Result<(), Box<dyn std::error::Error>> {
        let schema = SymbolicCode::from_static("DUPLICATE_KEY")
            .ok_or("DUPLICATE_KEY should be registered")?;
        check_assert_eq!(schema.category(), Some(CodeCategory::Schema));

        let gate = SymbolicCode::from_static("EXPRESSION_STACK_EXCEEDED")
            .ok_or("EXPRESSION_STACK_EXCEEDED should be registered")?;
        check_assert_eq!(gate.category(), Some(CodeCategory::Gate));

        let runtime = SymbolicCode::from_static("RUNTIME_TIMEOUT")
            .ok_or("RUNTIME_TIMEOUT should be registered")?;
        check_assert_eq!(runtime.category(), Some(CodeCategory::Runtime));
        Ok(())
    }

    #[test]
    fn symbolic_code_from_str_accepts_registered_name() -> Result<(), Box<dyn std::error::Error>> {
        let code: SymbolicCode = "DUPLICATE_KEY".parse()?;
        check_assert_eq!(code.as_str(), "DUPLICATE_KEY");
        Ok(())
    }

    #[test]
    fn symbolic_code_from_str_rejects_unknown_name() {
        let result: Result<SymbolicCode, _> = "BOGUS_CODE".parse();
        assert!(result.is_err());
    }

    #[test]
    fn registry_symbolic_to_numeric_roundtrip() {
        let numeric = symbolic_to_numeric("DUPLICATE_KEY");
        assert_eq!(numeric, Some(0x0101));

        let symbolic = numeric_to_symbolic(0x0101);
        assert_eq!(symbolic, Some("DUPLICATE_KEY"));
    }

    #[test]
    fn registry_all_codes_non_zero() {
        for entry in CODE_REGISTRY {
            assert_ne!(
                entry.numeric, 0,
                "code {} has zero numeric value",
                entry.symbolic
            );
        }
    }

    #[test]
    fn registry_no_duplicate_numeric() {
        for (i, left) in CODE_REGISTRY.iter().enumerate() {
            for right in CODE_REGISTRY.iter().skip(i.saturating_add(1)) {
                assert_ne!(
                    left.numeric, right.numeric,
                    "duplicate numeric {:04X} for {} and {}",
                    left.numeric, left.symbolic, right.symbolic,
                );
            }
        }
    }

    #[test]
    fn registry_no_duplicate_symbolic() {
        for (i, left) in CODE_REGISTRY.iter().enumerate() {
            for (j, right) in CODE_REGISTRY.iter().enumerate().skip(i.saturating_add(1)) {
                assert_ne!(
                    left.symbolic, right.symbolic,
                    "duplicate symbolic '{}' at indices {} and {}",
                    left.symbolic, i, j,
                );
            }
        }
    }

    #[test]
    fn registry_runtime_codes_2020_2028_are_registered() -> Result<(), Box<dyn std::error::Error>> {
        let expected: [(&str, u16); 8] = [
            ("ROLLBACK_FAILED", 0x2020),
            ("ADMISSION_ACTION_REGISTRY_MISMATCH", 0x2021),
            ("ADMISSION_ACTION_ABI_DIGEST_MISMATCH", 0x2022),
            ("RETRY_BLOCKED_ON_UNDRAINED_JOURNAL", 0x2023),
            ("PER_RUN_QUEUE_DEPTH_EXCEEDED", 0x2024),
            ("COMPAT_GATE_BLOCKED", 0x2025),
            ("OPEN_GATE_CAPACITY_EXCEEDED", 0x2027),
            ("OPEN_GATE_CAPACITY_ZERO", 0x2028),
        ];
        for (symbolic, numeric) in expected {
            check_assert_eq!(symbolic_to_numeric(symbolic), Some(numeric));
            check_assert_eq!(numeric_to_symbolic(numeric), Some(symbolic));
            let entry = CODE_REGISTRY
                .iter()
                .find(|entry| entry.numeric == numeric)
                .ok_or("registered runtime code must have a registry entry")?;
            check_condition!(!entry.deprecated);
            check_assert_eq!(entry.category, CodeCategory::Storage);
            let code = DiagnosticCode::new(numeric);
            check_assert_eq!(
                code.symbolic_code().map(SymbolicCode::as_str),
                Some(symbolic)
            );
            check_assert_eq!(code.category(), Some(CodeCategory::Storage));
            check_assert_eq!(DiagnosticCode::from_str(&code.to_string()), Ok(code));
        }
        Ok(())
    }

    #[test]
    fn registry_storage_boundary_codes_are_registered() -> Result<(), Box<dyn std::error::Error>> {
        let expected: [(&str, u16); 12] = [
            ("INVALID_CONFIG", 0x4033),
            ("UNSUPPORTED_READ_ONLY", 0x4034),
            ("REPLAY_KEY_PAYLOAD_MISMATCH", 0x4040),
            ("REPLAY_ENVELOPE_SEQUENCE_MISMATCH", 0x4041),
            ("EMERGENCY_DENY_UNSUPPORTED_VERSION", 0x4042),
            ("EMERGENCY_DENY_MALFORMED", 0x4043),
            ("APPEND_BEFORE_RETAINED_BASELINE", 0x4044),
            ("NO_DURABLE_SNAPSHOT", 0x4101),
            ("INCOMPLETE_TRIM", 0x4102),
            ("RETENTION_POLICY_BLOCKS", 0x4103),
            ("DESTRUCTIVE_TRIM_DISABLED", 0x4104),
            ("VERIFICATION_WARNING_SCHEMA_MISMATCH", 0x5001),
        ];
        for (symbolic, numeric) in expected {
            check_assert_eq!(symbolic_to_numeric(symbolic), Some(numeric));
            check_assert_eq!(numeric_to_symbolic(numeric), Some(symbolic));
            let entry = CODE_REGISTRY
                .iter()
                .find(|entry| entry.numeric == numeric)
                .ok_or("registered storage code must have a registry entry")?;
            check_condition!(!entry.deprecated);
            check_assert_eq!(entry.category, CodeCategory::RuntimeBoundary);
            let code = DiagnosticCode::new(numeric);
            check_assert_eq!(
                code.symbolic_code().map(SymbolicCode::as_str),
                Some(symbolic)
            );
            check_assert_eq!(code.category(), Some(CodeCategory::RuntimeBoundary));
            check_assert_eq!(DiagnosticCode::from_str(&code.to_string()), Ok(code));
        }
        Ok(())
    }

    #[test]
    fn registry_ipc_codes_3001_300e_are_registered() -> Result<(), Box<dyn std::error::Error>> {
        let expected: [(&str, u16); 14] = [
            ("IPC_QUEUE_FULL", 0x3001),
            ("IPC_DISCONNECTED", 0x3002),
            ("IPC_INGRESS_PAYLOAD_TOO_LARGE", 0x3003),
            ("IPC_INVALID_MAGIC", 0x3004),
            ("IPC_UNSUPPORTED_VERSION", 0x3005),
            ("IPC_UNKNOWN_COMMAND", 0x3006),
            ("IPC_RESERVED_NON_ZERO", 0x3007),
            ("IPC_PAYLOAD_LENGTH_MISMATCH", 0x3008),
            ("IPC_HEADER_ENCODE_FAILED", 0x3009),
            ("IPC_HEADER_DECODE_FAILED", 0x300A),
            ("IPC_PAYLOAD_LENGTH_OUT_OF_RANGE", 0x300B),
            ("IPC_PAYLOAD_ENCODE_FAILED", 0x300C),
            ("IPC_PAYLOAD_DECODE_FAILED", 0x300D),
            ("IPC_RESPONSE_DECODE_FAILED", 0x300E),
        ];
        for (symbolic, numeric) in expected {
            check_assert_eq!(symbolic_to_numeric(symbolic), Some(numeric));
            check_assert_eq!(numeric_to_symbolic(numeric), Some(symbolic));
            let entry = CODE_REGISTRY
                .iter()
                .find(|entry| entry.numeric == numeric)
                .ok_or("registered IPC code must have a registry entry")?;
            check_condition!(!entry.deprecated);
            check_assert_eq!(entry.category, CodeCategory::Runtime);
            let code = DiagnosticCode::new(numeric);
            check_assert_eq!(
                code.symbolic_code().map(SymbolicCode::as_str),
                Some(symbolic)
            );
            check_assert_eq!(code.category(), Some(CodeCategory::Runtime));
            check_assert_eq!(DiagnosticCode::from_str(&code.to_string()), Ok(code));
        }
        Ok(())
    }

    #[test]
    fn diagnostic_code_symbolic_lookup_known_code() {
        let dc = DiagnosticCode::new(0x0101);
        let sc = dc.symbolic_code();
        assert_eq!(sc.map(SymbolicCode::as_str), Some("DUPLICATE_KEY"));
    }

    #[test]
    fn diagnostic_code_symbolic_lookup_unsupported_code() {
        let dc = DiagnosticCode::new(0xDEAD);
        let sc = dc.symbolic_code();
        assert!(sc.is_none());
    }

    #[test]
    fn symbolic_code_serde_json_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let code = SymbolicCode::from_static("DUPLICATE_KEY")
            .ok_or("DUPLICATE_KEY should be registered")?;
        let json = serde_json::to_string(&code)?;
        check_assert_eq!(json, "\"DUPLICATE_KEY\"");
        let restored: SymbolicCode = serde_json::from_str(&json)?;
        check_assert_eq!(restored, code);
        Ok(())
    }

    #[test]
    fn symbolic_code_serde_json_rejects_unknown() {
        let result: Result<SymbolicCode, _> = serde_json::from_str("\"BOGUS_CODE\"");
        assert!(result.is_err(), "unregistered codes must be rejected");
    }

    #[test]
    fn diagnostic_new_from_symbolic_code() -> Result<(), Box<dyn std::error::Error>> {
        let code = SymbolicCode::from_static("DUPLICATE_KEY")
            .ok_or("DUPLICATE_KEY should be registered")?;
        let diag = Diagnostic::new(
            code,
            Box::<str>::from("duplicate key found"),
            Severity::Error,
            Span::ZERO,
            None,
        );

        check_assert_eq!(diag.code, code);
        check_assert_eq!(diag.numeric_code.code(), 0x0101);
        check_assert_eq!(diag.message.as_ref(), "duplicate key found");
        check_assert_eq!(diag.severity, Severity::Error);
        check_assert_eq!(diag.numeric_code.symbolic_code(), Some(code));
        Ok(())
    }

    #[test]
    fn diagnostic_from_numeric_when_registered() -> Result<(), Box<dyn std::error::Error>> {
        let diag = Diagnostic::from_numeric(
            DiagnosticCode::new(0x0101),
            Box::<str>::from("duplicate key"),
            Severity::Error,
            Span::ZERO,
            None,
        )
        .ok_or("registered numeric code should construct a Diagnostic")?;

        check_assert_eq!(diag.code.as_str(), "DUPLICATE_KEY");
        check_assert_eq!(diag.numeric_code.code(), 0x0101);
        Ok(())
    }

    #[test]
    fn diagnostic_from_numeric_when_unregistered() {
        let diag = Diagnostic::from_numeric(
            DiagnosticCode::new(0xDEAD),
            Box::<str>::from("unknown"),
            Severity::Error,
            Span::ZERO,
            None,
        );

        assert!(diag.is_none());
    }

    #[test]
    fn diagnostic_code_parse_error_invalid_format_when_missing_prefix() {
        let result = DiagnosticCode::from_str("0101");
        assert_eq!(result, Err(DiagnosticCodeParseError::InvalidFormat));
    }

    #[test]
    fn diagnostic_code_parse_error_invalid_format_when_hex_digits() {
        let result = DiagnosticCode::from_str("E010G");
        assert_eq!(result, Err(DiagnosticCodeParseError::InvalidFormat));
    }

    #[test]
    fn diagnostic_code_parse_error_invalid_format_when_too_short() {
        let result = DiagnosticCode::from_str("E01");
        assert_eq!(result, Err(DiagnosticCodeParseError::InvalidFormat));
    }

    #[test]
    fn diagnostic_code_parse_error_invalid_format_when_too_long() {
        let result = DiagnosticCode::from_str("E010101");
        assert_eq!(result, Err(DiagnosticCodeParseError::InvalidFormat));
    }

    #[test]
    fn diagnostic_code_parse_error_invalid_format_when_empty() {
        let result = DiagnosticCode::from_str("");
        assert_eq!(result, Err(DiagnosticCodeParseError::InvalidFormat));
    }

    #[test]
    fn diagnostic_code_parse_error_unsupported_code_when_out_of_range() {
        let result = DiagnosticCode::from_str("E0410");
        assert_eq!(result, Err(DiagnosticCodeParseError::UnsupportedCode));
    }

    #[test]
    fn diagnostic_code_parse_error_unsupported_code_when_fully_outside_ranges() {
        let result = DiagnosticCode::from_str("E9999");
        assert_eq!(result, Err(DiagnosticCodeParseError::UnsupportedCode));
    }

    #[test]
    fn is_supported_code_accepts_e0501() {
        assert!(is_supported_code(0x0501));
    }

    #[test]
    fn is_supported_code_accepts_e0601() {
        assert!(is_supported_code(0x0601));
    }

    #[test]
    fn is_supported_code_accepts_e4020() {
        assert!(is_supported_code(0x4020));
    }

    #[test]
    fn is_supported_code_accepts_e402e() {
        assert!(is_supported_code(0x402E));
    }

    #[test]
    fn is_supported_code_rejects_e0604() {
        assert!(!is_supported_code(0x0604));
    }

    #[test]
    fn is_supported_code_accepts_e3020() {
        assert!(is_supported_code(0x3020), "ACTION_RESULT_AUDIT_MISMATCH");
    }

    #[test]
    fn is_supported_code_accepts_e3021() {
        assert!(is_supported_code(0x3021), "ACTION_TYPE_CONSTRAINT_FAIL");
    }

    #[test]
    fn is_supported_code_accepts_e3022() {
        assert!(is_supported_code(0x3022), "ACTION_CIRCUIT_BREAKER_OPEN");
    }

    #[test]
    fn is_supported_code_rejects_e301c_through_e301f() {
        for code in 0x301Cu16..=0x301F {
            assert!(!is_supported_code(code), "E{:04X} must be rejected", code);
        }
    }

    #[test]
    fn category_from_numeric_fallback_matches_runtime_boundary_high_bytes() {
        use CodeCategory::*;
        for (code, category) in [
            (0x01ff, Schema),
            (0x02ff, Reference),
            (0x03ff, ControlFlow),
            (0x04ff, TypeTaint),
            (0x05ff, Gate),
            (0x06ff, ContractDiscovery),
            (0x10ff, Compilation),
            (0x11ff, WorkflowIr),
            (0x12ff, Expression),
            (0x13ff, Accessor),
            (0x14ff, Lowering),
            (0x15ff, Lifecycle),
            (0x20ff, Storage),
            (0x30ff, Runtime),
            (0x32ff, Ipc),
            (0x33ff, Lifecycle),
        ] {
            assert_eq!(
                crate::diagnostic::category_from_numeric(code),
                category,
                "{code:04x}"
            );
        }
        assert_eq!(
            crate::diagnostic::category_from_numeric(0x40FF),
            CodeCategory::RuntimeBoundary
        );
        assert_eq!(
            crate::diagnostic::category_from_numeric(0x41FF),
            CodeCategory::RuntimeBoundary
        );
        assert_eq!(
            crate::diagnostic::category_from_numeric(0x50FF),
            CodeCategory::RuntimeBoundary
        );
        assert_eq!(
            crate::diagnostic::category_from_numeric(0x9901),
            CodeCategory::Internal
        );
    }
}

#[test]
fn symbolic_names_serde_wire_contract() -> Result<(), Box<dyn std::error::Error>> {
    use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};
    for entry in CODE_REGISTRY {
        let encoded = serde_json::to_string(entry.symbolic)?;
        let code: SymbolicCode = serde_json::from_str(&encoded)?;
        check_assert_eq!(code.as_str(), entry.symbolic);
        check_assert_eq!(Some(code), SymbolicCode::from_static(entry.symbolic));
        check_assert_eq!(serde_json::to_string(&code)?, encoded);
    }
    for unknown in ["__UNKNOWN__", "NOT_A_CODE", "", "RANDOM_STRING_123"] {
        check_condition!(
            serde_json::from_str::<SymbolicCode>(&serde_json::to_string(unknown)?).is_err()
        );
    }
    Ok(())
}

#[test]
fn numeric_lookup_and_parser_match_registry_including_gaps() -> Result<(), String> {
    use crate::diagnostic::{
        CODE_REGISTRY, DiagnosticCode, DiagnosticCodeParseError, is_supported_code,
    };
    let mut entries = std::collections::BTreeMap::new();
    for entry in CODE_REGISTRY {
        check_condition!(entries.insert(entry.numeric, entry).is_none());
    }
    for raw in 0..=u16::MAX {
        let code = DiagnosticCode::new(raw);
        let expected = entries.get(&raw);
        check_assert_eq!(is_supported_code(raw), expected.is_some());
        check_assert_eq!(code.category(), expected.map(|entry| entry.category));
        check_assert_eq!(
            code.symbolic_code().map(|s| s.as_str()),
            expected.map(|entry| entry.symbolic)
        );
        check_assert_eq!(
            format!("E{raw:04X}").parse::<DiagnosticCode>(),
            expected
                .map(|_| code)
                .ok_or(DiagnosticCodeParseError::UnsupportedCode)
        );
    }
    Ok(())
}

#[test]
fn e_code_requires_ascii_digits_but_accepts_lowercase_hex() -> Result<(), String> {
    use crate::diagnostic::{DiagnosticCode, DiagnosticCodeParseError};
    check_assert_eq!(
        "E010b".parse(),
        Ok::<_, DiagnosticCodeParseError>(DiagnosticCode::new(0x010b))
    );
    for malformed in ["E01é", "E０101", "Ｅ0101", "E010\0", "e0101", "E0101\n"] {
        check_assert_eq!(
            malformed.parse::<DiagnosticCode>(),
            Err(DiagnosticCodeParseError::InvalidFormat)
        );
    }
    Ok(())
}
