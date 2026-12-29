#![forbid(unsafe_code)]

use crate::diagnostic::{
    CODE_REGISTRY, DiagnosticCode, SymbolicCode, is_registered_numeric, is_registered_symbolic,
};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // Production lookups scan at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_from_static_validation() {
        {
            // A symbolic index covers all registered entries without nested scans.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            let result = SymbolicCode::from_static(entry.symbolic);
            assert!(result.is_some(), "Registered code should return Some");
            if let Some(code) = result {
                assert_eq!(
                    code.as_str(),
                    entry.symbolic,
                    "SymbolicCode should preserve the symbolic string"
                );
            }
        }
    }

    #[kani::proof]
    // Production lookups scan at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_from_static_rejects_unknown() {
        let result = SymbolicCode::from_static("__DEFINITELY_NOT_REGISTERED__");
        assert!(result.is_none(), "Unregistered string must return None");

        let empty_result = SymbolicCode::from_static("");
        assert!(empty_result.is_none(), "Empty string must return None");

        {
            // A symbolic index covers all registered entries without nested scans.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            let result = SymbolicCode::from_static(entry.symbolic);
            assert!(result.is_some());
        }
    }

    #[kani::proof]
    // Production lookups scan at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_arbitrary_symbolic_code_registered() {
        let code: SymbolicCode = kani::any();
        assert!(
            is_registered_symbolic(code.as_str()),
            "Arbitrary SymbolicCode must be registered in production CODE_REGISTRY"
        );
    }

    #[kani::proof]
    // Production lookups scan at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_arbitrary_diagnostic_code_agreement() {
        let raw: u16 = kani::any();
        let member = super::super::registered(raw);
        assert_eq!(crate::diagnostic::is_registered_numeric(raw), member);

        let dc = DiagnosticCode::new(raw);
        let first = dc.symbolic_code();
        let second = dc.symbolic_code();
        assert_eq!(
            first, second,
            "symbolic_code() must be deterministic on production types"
        );
        if is_registered_numeric(raw) {
            assert!(
                first.is_some(),
                "Registered numeric must resolve via production symbolic_code"
            );
            if let Some(sym) = first {
                assert_eq!(
                    sym.numeric_code(),
                    Some(raw),
                    "Production numeric_code must round-trip the input"
                );
            }
        } else {
            assert!(
                first.is_none(),
                "Unregistered numeric must return None from production symbolic_code"
            );
        }
    }
}
