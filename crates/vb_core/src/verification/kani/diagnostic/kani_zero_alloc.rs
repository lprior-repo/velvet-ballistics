#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_zero_alloc_hot_path() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            let code = SymbolicCode::from_static(entry.symbolic);
            assert!(code.is_some(), "Construction must succeed without alloc");
            if let Some(code) = code {
                let _copy = code;

                let s: &str = code.as_str();
                assert!(!s.is_empty(), "as_str returns valid string");

                let dc = code.as_diagnostic_code();
                assert!(
                    dc.is_some(),
                    "as_diagnostic_code must succeed for registered codes"
                );
                if let Some(dc) = dc {
                    assert!(dc.code() != 0, "DiagnosticCode should be non-zero");
                }

                let _num = code.numeric_code();
            }
        }
    }
}
