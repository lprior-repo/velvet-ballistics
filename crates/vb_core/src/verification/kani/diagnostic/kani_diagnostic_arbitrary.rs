#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, SymbolicCode};

impl kani::Arbitrary for DiagnosticCode {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

impl kani::Arbitrary for SymbolicCode {
    fn any() -> Self {
        let idx = kani::any::<usize>() % CODE_REGISTRY.len();
        match SymbolicCode::from_static(CODE_REGISTRY[idx].symbolic) {
            Some(code) => code,
            None => panic!("registered symbol must resolve"),
        }
    }
}
