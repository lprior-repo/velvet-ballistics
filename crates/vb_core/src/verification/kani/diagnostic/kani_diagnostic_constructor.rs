#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, Diagnostic, Severity, SymbolicCode};
use crate::span::Span;

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_diagnostic_constructor_consistency() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            if let Some(sym) = SymbolicCode::from_static(entry.symbolic) {
                let diagnostic = Diagnostic::new(
                    sym,
                    Box::<str>::from("test message"),
                    Severity::Error,
                    Span::ZERO,
                    None,
                );
                let reversed = diagnostic.numeric_code.symbolic_code();
                assert!(
                    reversed.is_some(),
                    "numeric_code must resolve to a SymbolicCode"
                );
                assert_eq!(
                    reversed,
                    Some(sym),
                    "Reverse lookup must return the original SymbolicCode"
                );
                assert_eq!(
                    diagnostic.code, sym,
                    "Diagnostic.code must match the input SymbolicCode"
                );
                assert_eq!(
                    diagnostic.numeric_code.code(),
                    entry.numeric,
                    "Numeric code must match the registry entry for this SymbolicCode"
                );
            } else {
                kani::assert(false, "registered symbolic must construct");
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_diagnostic_no_mismatch() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            if let Some(sym) = SymbolicCode::from_static(entry.symbolic) {
                let diagnostic = Diagnostic::new(
                    sym,
                    Box::<str>::from("test message"),
                    Severity::Error,
                    Span::ZERO,
                    None,
                );
                let numeric_sym = diagnostic.numeric_code.symbolic_code();
                assert_eq!(
                    numeric_sym,
                    Some(sym),
                    "Invariant: numeric_code.symbolic_code() must equal Some(code)"
                );

                assert_eq!(
                    diagnostic.numeric_code.code(),
                    entry.numeric,
                    "Numeric code must match the registry entry for this SymbolicCode"
                );
            } else {
                kani::assert(false, "registered symbolic must construct");
            }
        }
    }
}
