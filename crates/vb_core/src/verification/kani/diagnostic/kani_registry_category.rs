#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, category_from_numeric};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_registry_category_match() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            assert_eq!(
                category_from_numeric(entry.numeric),
                entry.category,
                "Production category_from_numeric must return the registry category"
            );
        }
    }

    // Evaluate both production decisions for every registry entry. The
    // solver selects the row, without unwinding a nested registry scan.
    const CATEGORIES: [(u8, Option<u8>, u16, u8); CODE_REGISTRY.len()] = {
        let mut table = [(0, None, 0, 0); CODE_REGISTRY.len()];
        let mut i = 0;
        while i < CODE_REGISTRY.len() {
            let entry = CODE_REGISTRY[i];
            let actual = match DiagnosticCode::new(entry.numeric).category() {
                Some(category) => Some(category as u8),
                None => None,
            };
            table[i] = (
                entry.category as u8,
                actual,
                entry.numeric,
                category_from_numeric(entry.numeric) as u8,
            );
            i += 1;
        }
        table
    };

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_diagnostic_code_category_match() {
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        let (expected, actual, _, _) = CATEGORIES[i];
        assert_eq!(
            actual,
            Some(expected),
            "Production DiagnosticCode::category must match the registry"
        );
    }

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_registry_schema_low_byte_nonzero() {
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        let (expected, _, numeric, actual) = CATEGORIES[i];
        assert_eq!(actual, expected);
        assert!(
            numeric & 0xff != 0,
            "low byte must be non-zero (reserved for sentinel)"
        );
    }
}
