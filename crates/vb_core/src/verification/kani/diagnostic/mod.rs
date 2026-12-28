#![forbid(unsafe_code)]

pub mod kani_determinism;
pub mod kani_diagnostic_arbitrary;
pub mod kani_diagnostic_constructor;
pub mod kani_from_str_compat;
pub mod kani_is_supported_code;
pub mod kani_registry_bijection;
pub mod kani_registry_category;
pub mod kani_reverse_lookup;
pub mod kani_serde_roundtrip;
pub mod kani_span_try_new;
pub mod kani_symbolic_code_validation;
pub mod kani_zero_alloc;

// Run both real lookups per registered input before symbolic selection. This
// avoids constructing a 285-way symbolic string pointer inside CBMC.
const REVERSE: [(bool, bool, bool); crate::diagnostic::CODE_REGISTRY.len()] = {
    use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode};
    let mut results = [(false, false, false); CODE_REGISTRY.len()];
    let mut i = 0;
    while i < CODE_REGISTRY.len() {
        let entry = CODE_REGISTRY[i];
        let dc = DiagnosticCode::new(entry.numeric);
        let pair = (dc.symbolic_code(), dc.symbolic_code());
        if let (Some(first), Some(second)) = pair {
            results[i] = (
                true,
                names_equal(first.as_str(), second.as_str()),
                names_equal(first.as_str(), entry.symbolic),
            );
        }
        i += 1;
    }
    results
};

const fn names_equal(a: &str, b: &str) -> bool {
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    while let ([x, xs @ ..], [y, ys @ ..]) = (left, right) {
        if *x != *y {
            return false;
        }
        left = xs;
        right = ys;
    }
    left.is_empty() && right.is_empty()
}
