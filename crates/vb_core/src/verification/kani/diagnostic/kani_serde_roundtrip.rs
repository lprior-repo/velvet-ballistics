#![forbid(unsafe_code)]

use core::str::FromStr as _;

use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};

fn serialize_symbolic_code(code: &SymbolicCode) -> String {
    format!("\"{}\"", code.as_str())
}

fn deserialize_symbolic_code(json_str: &str) -> Result<SymbolicCode, String> {
    let inner = json_str.trim_matches('"');
    SymbolicCode::from_str(inner).map_err(|_| format!("Unknown symbolic code: {inner}"))
}

fn roundtrip(code: &SymbolicCode) -> Result<SymbolicCode, String> {
    let serialized = serialize_symbolic_code(code);
    deserialize_symbolic_code(&serialized)
}

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_serde_roundtrip() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            if let Some(code) = SymbolicCode::from_static(entry.symbolic) {
                let serialized = serialize_symbolic_code(&code);
                assert!(
                    serialized.contains(entry.symbolic),
                    "Serialized form must contain the symbolic name"
                );

                let deserialized = deserialize_symbolic_code(&serialized);
                assert!(
                    deserialized.is_ok(),
                    "Deserialization must succeed for registered codes"
                );
                assert_eq!(
                    deserialized.map(|code| code.as_str()),
                    Ok(entry.symbolic),
                    "Deserialized SymbolicCode must match original"
                );

                let rt = roundtrip(&code);
                assert!(rt.is_ok(), "Round-trip must succeed");
                assert_eq!(
                    rt.map(|code| code.as_str()),
                    Ok(code.as_str()),
                    "Round-trip identity must hold"
                );
            } else {
                kani::assert(false, "registered symbolic must construct");
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_serde_rejects_unknown() {
        let unknown = [
            "\"__UNKNOWN__\"",
            "\"NOT_A_CODE\"",
            "\"\"",
            "\"RANDOM_STRING_123\"",
        ];
        for s in unknown.iter() {
            let result = deserialize_symbolic_code(s);
            assert!(result.is_err(), "Unknown code '{}' must be rejected", s);
        }
    }
}
