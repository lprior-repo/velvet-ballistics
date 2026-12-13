#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, SymbolicCode};

impl kani::Arbitrary for DiagnosticCode {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for SymbolicCode {
    fn any() -> Self {
        let idx: usize = kani::any();
        kani::assume(idx < CODE_REGISTRY.len());
        let mut selected = SymbolicCode::INTERNAL_INVARIANT;
        for (i, entry) in CODE_REGISTRY.iter().enumerate() {
            if i == idx {
                if let Some(code) = SymbolicCode::from_static(entry.symbolic) {
                    selected = code;
                }
            }
        }
        selected
    }
}
