#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, SymbolicCode};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // Production lookups scan at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_zero_alloc_hot_path() {
        {
            // A symbolic index covers all registered entries without nested scans.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let checks = super::super::name_checks(i);
            assert!(
                checks.constructed,
                "Registered code must borrow its static name"
            );
            assert!(checks.nonempty, "as_str returns valid string");
            assert!(
                checks.numeric,
                "numeric and diagnostic codes match the non-zero entry"
            );
            // Retain the actual pointer identity check. Resolve each borrowed
            // input at compile time, but do the address comparison in Kani.
            const BORROWS: [(Option<SymbolicCode>, &str); CODE_REGISTRY.len()] = {
                let mut rows = [(None, ""); CODE_REGISTRY.len()];
                let mut j = 0;
                while j < CODE_REGISTRY.len() {
                    let name = CODE_REGISTRY[j].symbolic;
                    rows[j] = (SymbolicCode::from_static(name), name);
                    j += 1;
                }
                rows
            };
            let (code, name) = BORROWS[i];
            let Some(code) = code else {
                unreachable!("registered name rejected")
            };
            let _copy = code;
            assert!(core::ptr::eq(code.as_str(), name));
        }
    }
}
