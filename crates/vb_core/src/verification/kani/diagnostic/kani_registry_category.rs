#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, category_from_numeric};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_registry_category_match() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            assert_eq!(
                category_from_numeric(entry.numeric),
                entry.category,
                "Production category_from_numeric must return the registry category"
            );
        }
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_diagnostic_code_category_match() {
        for i in 0..CODE_REGISTRY.len() {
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
    #[kani::unwind(300)]
    fn kani_registry_schema_low_byte_nonzero() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            let low_byte = entry.numeric & 0xFF;
            assert!(
                low_byte != 0,
                "Entry '{}': low byte must be non-zero (reserved for sentinel)",
                entry.symbolic
            );
        }
    }
}
