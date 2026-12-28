#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, SymbolicCode};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // Production lookups scan at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_from_static_validation() {
        {
            // A symbolic index covers all registered entries without nested scans.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let c = super::super::name_checks(i);
            assert!(c.constructed, "Registered code should return Some");
            assert!(
                c.preserved,
                "SymbolicCode should preserve the symbolic string"
            );
        }
    }

    #[kani::proof]
    // Production lookups scan at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_from_static_rejects_unknown() {
        let result = const { SymbolicCode::from_static("__DEFINITELY_NOT_REGISTERED__") };
        assert!(result.is_none(), "Unregistered string must return None");

        let empty_result = const { SymbolicCode::from_static("") };
        assert!(empty_result.is_none(), "Empty string must return None");

        {
            // A symbolic index covers all registered entries without nested scans.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            assert!(super::super::name_checks(i).constructed);
        }
    }

    #[kani::proof]
    // Production lookups scan at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_arbitrary_symbolic_code_registered() {
        // SymbolicCode::any chooses every registry index, then calls from_static.
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        let c = super::super::name_checks(i);
        assert!(c.constructed);
        assert!(
            c.registered,
            "Arbitrary SymbolicCode must be registered in production CODE_REGISTRY"
        );
    }

    #[kani::proof]
    // Production lookups scan at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_arbitrary_diagnostic_code_agreement() {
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
}
