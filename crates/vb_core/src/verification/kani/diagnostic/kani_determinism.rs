#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_symbolic_code_determinism() {
        // A symbolic index checks every registered input, and an
        // independent raw word checks every nonmember, including gaps.
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        let (resolved, deterministic, _) = super::super::REVERSE[i];
        let (registered, found, roundtrip) = super::super::NUMERIC_CHECKS[i];
        assert!(
            resolved,
            "Registered numeric must resolve via production symbolic_code"
        );
        assert!(
            deterministic,
            "symbolic_code() must be deterministic on production types"
        );
        assert!(registered, "Returned SymbolicCode must be in the registry");
        assert!(found, "Registry numeric must match input");
        assert!(
            roundtrip,
            "Production numeric_code must round-trip the input"
        );
        let raw: u16 = kani::any();
        if !super::super::registered(raw) {
            let dc = DiagnosticCode::new(raw);
            assert!(!crate::diagnostic::is_registered_numeric(raw));
            assert!(
                dc.symbolic_code().is_none(),
                "Unregistered numeric must return None from production symbolic_code"
            );
            assert!(dc.symbolic_code().is_none(), "second lookup must also miss");
        }
    }

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_symbolic_code_consistency() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let (resolved, consistent, _) = super::super::REVERSE[i];
            assert!(resolved, "Registered code must resolve");
            assert!(consistent, "Must be consistent");
        }
    }
}
