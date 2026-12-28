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
            let (resolved, _, matches_entry) = super::super::REVERSE[i];
            assert!(
                resolved,
                "Registered numeric code must resolve via symbolic_code()"
            );
            assert!(
                matches_entry,
                "symbolic_code() must return the matching SymbolicCode"
            );
        }
    }

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_reverse_lookup_returns_none_outside() {
        const TEST_VALUES: [u16; 20] = [
            0x0000, 0x0001, 0x0100, 0x010C, 0x01FF, 0x0200, 0x0206, 0x02FF, 0x0300, 0x030A, 0x03FF,
            0x0400, 0x040D, 0x04FF, 0x0500, 0x0514, 0x05FF, 0x0600, 0x0604, 0xFFFF,
        ];
        const OUTSIDE: bool = {
            let mut i = 0;
            let mut valid = true;
            while i < TEST_VALUES.len() {
                let raw = TEST_VALUES[i];
                if !is_registered_numeric(raw) && DiagnosticCode::new(raw).symbolic_code().is_some()
                {
                    valid = false;
                }
                i += 1;
            }
            valid
        };
        assert!(OUTSIDE, "Unregistered numeric code must return None");
    }
}
