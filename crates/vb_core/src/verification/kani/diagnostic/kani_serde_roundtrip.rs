#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};

fn serialize_symbolic_code(code: &SymbolicCode) -> String {
    match serde_json::to_string(code) {
        Ok(json) => json,
        Err(_) => panic!("registered symbolic code must serialize"),
    }
}

fn deserialize_symbolic_code(json: &str) -> Result<SymbolicCode, serde_json::Error> {
    serde_json::from_str(json)
}

fn roundtrip(code: &SymbolicCode) -> Result<SymbolicCode, serde_json::Error> {
    deserialize_symbolic_code(&serialize_symbolic_code(code))
}

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_serde_roundtrip() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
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
                    deserialized.ok().map(|code| code.as_str()),
                    Some(entry.symbolic),
                    "Deserialized SymbolicCode must match original"
                );

                let rt = roundtrip(&code);
                assert!(rt.is_ok(), "Round-trip must succeed");
                assert_eq!(
                    rt.ok().map(|code| code.as_str()),
                    Some(code.as_str()),
                    "Round-trip identity must hold"
                );
                kani::cover!(i == 0, "first name");
                kani::cover!(i == CODE_REGISTRY.len() - 1, "last name");
            } else {
                kani::assert(false, "registered symbolic must construct");
            }
        }
    }

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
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
            kani::cover!(*s == "\"\"" && result.is_err(), "empty name");
        }
    }
}
