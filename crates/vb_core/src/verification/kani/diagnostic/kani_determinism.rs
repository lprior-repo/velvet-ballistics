#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_symbolic_code_determinism() {
        let raw: u16 = kani::any();
        let member = super::super::registered(raw);
        assert_eq!(crate::diagnostic::is_registered_numeric(raw), member);

        let dc = DiagnosticCode::new(raw);

        let result1 = dc.symbolic_code();

        let result2 = dc.symbolic_code();

        assert_eq!(
            result1, result2,
            "symbolic_code() must be deterministic: two calls must return same result"
        );

        assert_eq!(result1.is_some(), member);
        if let Some(sym) = result1 {
            assert_eq!(sym.numeric_code(), Some(raw));
            let found_in_registry = CODE_REGISTRY.iter().any(|e| e.symbolic == sym.as_str());
            assert!(
                found_in_registry,
                "Returned SymbolicCode must be in the registry"
            );

            let entry_numeric = CODE_REGISTRY
                .iter()
                .find(|e| e.symbolic == sym.as_str())
                .map(|e| e.numeric);
            assert_eq!(
                entry_numeric,
                Some(raw),
                "Registry numeric must match input"
            );
        }
    }

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_symbolic_code_consistency() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            let dc = DiagnosticCode::new(entry.numeric);
            let result = dc.symbolic_code();
            assert!(result.is_some(), "Registered code must resolve");
            let result2 = dc.symbolic_code();
            assert_eq!(result, result2, "Must be consistent");
        }
    }
}
