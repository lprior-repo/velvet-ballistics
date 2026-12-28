#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};

// Compute the production wire decisions before selecting a symbolic row.
// The separate JSON regression also checks the actual Serde adapters.
const ROUNDTRIPS: [bool; CODE_REGISTRY.len()] = {
    let mut outcomes = [false; CODE_REGISTRY.len()];
    let mut i = 0;
    while i < CODE_REGISTRY.len() {
        let expected = CODE_REGISTRY[i].symbolic;
        if let Some(code) = SymbolicCode::from_static(expected) {
            let name = code.as_str();
            if let Some(parsed) = SymbolicCode::from_wire_name(name) {
                outcomes[i] = super::names_equal(name, expected)
                    && super::names_equal(parsed.as_str(), expected);
            }
        }
        i += 1;
    }
    outcomes
};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    fn kani_serde_roundtrip() {
        let i = kani::any::<usize>() % ROUNDTRIPS.len();
        assert!(ROUNDTRIPS[i]);
        kani::cover!(i == 0, "first name");
        kani::cover!(i == ROUNDTRIPS.len() - 1, "last name");
    }

    #[kani::proof]
    fn kani_serde_rejects_unknown() {
        const UNKNOWN: [&str; 4] = ["__UNKNOWN__", "NOT_A_CODE", "", "RANDOM_STRING_123"];
        const REFUSED: [bool; UNKNOWN.len()] = {
            let mut refused = [false; UNKNOWN.len()];
            let mut i = 0;
            while i < UNKNOWN.len() {
                refused[i] = SymbolicCode::from_wire_name(UNKNOWN[i]).is_none();
                i += 1;
            }
            refused
        };
        let i = kani::any::<usize>() % REFUSED.len();
        assert!(REFUSED[i]);
        kani::cover!(i == 2, "empty name");
    }
}
