#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, is_registered_numeric};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_reverse_lookup() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            let dc = DiagnosticCode::new(entry.numeric);
            let result = dc.symbolic_code();
            assert!(
                result.is_some(),
                "Registered numeric code {:04X} must resolve via symbolic_code()",
                entry.numeric
            );
            if let Some(sym) = result {
                assert_eq!(
                    sym.as_str(),
                    entry.symbolic,
                    "symbolic_code() must return the matching SymbolicCode"
                );
            }
        }
    }

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_reverse_lookup_returns_none_outside() {
        let test_values: [u16; 20] = [
            0x0000, 0x0001, 0x0100, 0x010C, 0x01FF, 0x0200, 0x0206, 0x02FF, 0x0300, 0x030A, 0x03FF,
            0x0400, 0x040D, 0x04FF, 0x0500, 0x0514, 0x05FF, 0x0600, 0x0604, 0xFFFF,
        ];
        for code in test_values.iter() {
            if !is_registered_numeric(*code) {
                let dc = DiagnosticCode::new(*code);
                let result = dc.symbolic_code();
                assert!(
                    result.is_none(),
                    "Unregistered numeric code {:04X} must return None",
                    code
                );
            }
        }
    }
}
