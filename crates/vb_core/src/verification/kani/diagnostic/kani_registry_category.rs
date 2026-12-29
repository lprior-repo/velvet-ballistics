#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, category_from_numeric};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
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

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_diagnostic_code_category_match() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            let dc = DiagnosticCode::new(entry.numeric);
            assert_eq!(
                dc.category(),
                Some(entry.category),
                "Production DiagnosticCode::category must match the registry"
            );
        }
    }

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_registry_schema_low_byte_nonzero() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let entry = &CODE_REGISTRY[i];
            assert_eq!(category_from_numeric(entry.numeric), entry.category);
            let low_byte = entry.numeric & 0xFF;
            assert!(
                low_byte != 0,
                "Entry '{}': low byte must be non-zero (reserved for sentinel)",
                entry.symbolic
            );
        }
    }
}
