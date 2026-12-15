#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_core::diagnostic::{CODE_REGISTRY, SymbolicCode};

#[test]
fn serde_round_trip_preserves_code_for_all_registered_strings()
-> Result<(), Box<dyn std::error::Error>> {
    for entry in CODE_REGISTRY {
        let code = SymbolicCode::from_static(entry.symbolic)
            .ok_or_else(|| format!("'{}' must be registered", entry.symbolic))?;
        let json = serde_json::to_string(&code)?;
        let expected_json = format!("\"{}\"", entry.symbolic);
        check_assert_eq!(
            json,
            expected_json,
            "serialized JSON for '{}' must be '\"{}\"'",
            entry.symbolic,
            entry.symbolic
        );
        let deserialized: SymbolicCode = serde_json::from_str(&json)?;
        check_assert_eq!(
            deserialized,
            code,
            "serde round-trip must preserve identity for '{}'",
            entry.symbolic
        );
        check_assert_eq!(deserialized.as_str(), entry.symbolic);
    }
    Ok(())
}

#[test]
fn serialize_produces_json_string_of_symbolic_name() -> Result<(), Box<dyn std::error::Error>> {
    for name in &["DUPLICATE_KEY", "TYPE_MISMATCH", "LIMIT_EXCEEDED"] {
        let code = SymbolicCode::from_static(name)
            .ok_or_else(|| format!("'{name}' must be registered"))?;
        let json = serde_json::to_string(&code)?;
        check_assert_eq!(
            json,
            format!("\"{name}\""),
            "serialize for {name} must produce JSON string \"{name}\""
        );
    }
    Ok(())
}

#[test]
fn deserialize_rejects_unregistered_code_name() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"BOGUS_NOT_A_CODE\"");
    assert!(
        result.is_err(),
        "deserialize should reject unknown code name"
    );
}

#[test]
fn deserialize_rejects_non_string_json_types() {
    for input in &["123", "null", "[]", "{}", "true", "false"] {
        let result: Result<SymbolicCode, _> = serde_json::from_str(input);
        assert!(
            result.is_err(),
            "deserialize should reject non-string JSON: {input}"
        );
    }
}

#[test]
fn deserialize_rejects_empty_json_string() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"\"");
    assert!(result.is_err(), "deserialize should reject empty string");
}

#[test]
fn deserialize_rejects_wrong_case_registered_name() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"duplicate_key\"");
    assert!(
        result.is_err(),
        "deserialize should reject lowercase variant"
    );
}

#[test]
fn deserialize_rejects_number_instead_of_string() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("42");
    assert!(result.is_err(), "deserialize should reject number");
}

#[test]
fn deserialize_rejects_null() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("null");
    assert!(result.is_err(), "deserialize should reject null");
}

#[test]
fn deserialize_rejects_empty_object() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("{}");
    assert!(result.is_err(), "deserialize should reject object");
}

#[test]
fn deserialize_rejects_empty_array() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("[]");
    assert!(result.is_err(), "deserialize should reject array");
}
