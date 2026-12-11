//! Behavior tests: SymbolicCode serde integration.
//!
//! B-011, B-012, B-013: SymbolicCode Serialize/Deserialize
//! - Serialize produces a JSON string of the symbolic name
//! - Deserialize accepts registered symbolic names and rejects unknown names
//! - Deserialize rejects malformed JSON

#![forbid(unsafe_code)]

use vb_core::diagnostic::{CODE_REGISTRY, SymbolicCode};

// ---------------------------------------------------------------------------
// B-011: Serialize
// ---------------------------------------------------------------------------

#[test]
fn symbolic_code_serialize_produces_json_string_of_symbolic_name()
-> Result<(), Box<dyn std::error::Error>> {
    for entry in CODE_REGISTRY.iter().take(30) {
        let code = SymbolicCode::from_static(entry.symbolic).ok_or("registered")?;
        let json = serde_json::to_string(&code)?;
        let expected = format!("\"{}\"", entry.symbolic);
        assert_eq!(
            json, expected,
            "Serialize for '{}' must produce JSON string",
            entry.symbolic
        );
    }
    Ok(())
}

#[test]
fn symbolic_code_serialize_never_outputs_numeric_format() -> Result<(), Box<dyn std::error::Error>>
{
    let code = SymbolicCode::from_static("DUPLICATE_KEY").ok_or("registered")?;
    let json = serde_json::to_string(&code)?;
    let num = code
        .numeric_code()
        .ok_or("DUPLICATE_KEY must be registered")?;
    let numeric_fmt = format!("\"E{:04X}\"", num);
    assert_ne!(
        json, numeric_fmt,
        "Serialize must NOT produce numeric format '{}'",
        numeric_fmt
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// B-012: Deserialize — accepts registered names
// ---------------------------------------------------------------------------

#[test]
fn symbolic_code_deserialize_accepts_registered_name() -> Result<(), Box<dyn std::error::Error>> {
    let result: SymbolicCode = serde_json::from_str("\"DUPLICATE_KEY\"")?;
    assert_eq!(result.as_str(), "DUPLICATE_KEY");
    Ok(())
}

#[test]
fn symbolic_code_deserialize_accepts_all_registered_names_sample()
-> Result<(), Box<dyn std::error::Error>> {
    for entry in CODE_REGISTRY.iter().take(50) {
        let json = format!("\"{}\"", entry.symbolic);
        let result: SymbolicCode = serde_json::from_str(&json).map_err(|err| {
            format!(
                "should deserialize registered name '{}': {err}",
                entry.symbolic
            )
        })?;
        assert_eq!(result.as_str(), entry.symbolic);
    }
    Ok(())
}

#[test]
fn symbolic_code_serde_round_trip_all_registered_names() -> Result<(), Box<dyn std::error::Error>> {
    for entry in CODE_REGISTRY {
        let code = SymbolicCode::from_static(entry.symbolic).ok_or("registered")?;
        let json = serde_json::to_string(&code)?;
        let deserialized: SymbolicCode = serde_json::from_str(&json)?;
        assert_eq!(
            deserialized, code,
            "serde round-trip must preserve identity for '{}'",
            entry.symbolic
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// B-013: Deserialize — rejects unknown/malformed
// ---------------------------------------------------------------------------

#[test]
fn symbolic_code_deserialize_rejects_unknown_code_name() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"BOGUS_NOT_A_CODE\"");
    assert!(result.is_err(), "should reject unknown code name");
}

#[test]
fn symbolic_code_deserialize_rejects_empty_string() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"\"");
    assert!(result.is_err(), "should reject empty string");
}

#[test]
fn symbolic_code_deserialize_rejects_non_string_json() {
    for input in &["123", "null", "true", "false", "[]", "{}"] {
        let result: Result<SymbolicCode, _> = serde_json::from_str(input);
        assert!(
            result.is_err(),
            "deserialize should reject non-string JSON input: {input}"
        );
    }
}

#[test]
fn symbolic_code_deserialize_rejects_wrong_case() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"duplicate_key\"");
    assert!(result.is_err(), "should reject lowercase variant");
}

#[test]
fn symbolic_code_deserialize_rejects_whitespace_variant() {
    let result: Result<SymbolicCode, _> = serde_json::from_str("\" DUPLICATE_KEY \"");
    assert!(result.is_err(), "should reject whitespace-padded name");
}

#[test]
fn symbolic_code_deserialize_rejects_leading_trailing_spaces_in_json() {
    // JSON string with spaces - the spaces are part of the string value
    let result: Result<SymbolicCode, _> = serde_json::from_str("\"  DUPLICATE_KEY  \"");
    assert!(result.is_err(), "should reject string with extra spaces");
}
