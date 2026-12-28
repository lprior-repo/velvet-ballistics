#![forbid(unsafe_code)]

use crate::diagnostic::CODE_REGISTRY;

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_diagnostic_constructor_consistency() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let c = super::super::name_checks(i);
            assert!(c.constructed, "registered symbolic must construct");
            assert!(
                c.diagnostic_resolves,
                "numeric_code must resolve to a SymbolicCode"
            );
            assert!(
                c.diagnostic_roundtrip,
                "Reverse lookup must return the original SymbolicCode"
            );
            assert!(
                c.diagnostic_name,
                "Diagnostic.code must match the input SymbolicCode"
            );
            assert!(
                c.diagnostic_numeric,
                "Numeric code must match the registry entry for this SymbolicCode"
            );
        }
    }

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_diagnostic_no_mismatch() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let c = super::super::name_checks(i);
            assert!(c.constructed, "registered symbolic must construct");
            assert!(
                c.diagnostic_roundtrip,
                "Invariant: numeric_code.symbolic_code() must equal Some(code)"
            );
            assert!(
                c.diagnostic_numeric,
                "Numeric code must match the registry entry for this SymbolicCode"
            );
        }
    }
}
