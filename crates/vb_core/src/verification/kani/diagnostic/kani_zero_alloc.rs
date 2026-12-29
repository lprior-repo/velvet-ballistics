#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // Production lookups scan at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_zero_alloc_hot_path() {
        {
            // A symbolic index covers all registered entries without nested scans.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            let code = SymbolicCode::from_static(entry.symbolic);
            assert!(
                code.is_some(),
                "Registered code must borrow its static name"
            );
            if let Some(code) = code {
                let _copy = code;

                let s: &str = code.as_str();
                assert!(!s.is_empty(), "as_str returns valid string");

                let dc = code.as_diagnostic_code();
                assert!(
                    dc.is_some(),
                    "as_diagnostic_code must succeed for registered codes"
                );
                if let Some(dc) = dc {
                    assert!(dc.code() != 0, "DiagnosticCode should be non-zero");
                    assert_eq!(dc.code(), entry.numeric, "typed code must match registry");
                }

                assert!(core::ptr::eq(s, entry.symbolic));
                assert_eq!(code.numeric_code(), Some(entry.numeric));
            }
        }
    }
}
