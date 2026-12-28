#![forbid(unsafe_code)]

#[cfg(kani)]
mod harnesses {
    use crate::diagnostic::{CODE_REGISTRY, CodeEntry, numeric_to_symbolic};

    // Each entry is reachable. Independent calls cover every ordered pair,
    // including the last entry, without expanding a quadratic nested loop.
    fn entry() -> &'static CodeEntry {
        &CODE_REGISTRY[kani::any::<usize>() % CODE_REGISTRY.len()]
    }

    // The production lookups visit at most 285 entries plus loop exit.
    // The same bound covers all shorter symbolic-name byte comparisons.
    const _: () = assert!(CODE_REGISTRY.len() == 285);

    // Compare each unordered pair once. Inequality is symmetric, so this
    // includes both original symbolic orders, with only self-pairs omitted.
    const UNIQUE: (bool, bool) = {
        let mut i = 0;
        let mut unique = (true, true);
        while i < CODE_REGISTRY.len() {
            let mut j = 0;
            while j < i {
                let (a, b) = (CODE_REGISTRY[i], CODE_REGISTRY[j]);
                if super::super::names_equal(a.symbolic, b.symbolic) {
                    unique.0 = false;
                }
                if a.numeric == b.numeric {
                    unique.1 = false;
                }
                j += 1;
            }
            i += 1;
        }
        unique
    };

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_registry_bijection_unique_symbolic() {
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        assert!(UNIQUE.0, "Duplicate symbolic name detected");
        assert!(
            super::super::name_checks(i).direct,
            "Symbolic to numeric mismatch"
        );
    }

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_registry_bijection_unique_numeric() {
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        assert!(UNIQUE.1, "Duplicate numeric code detected");
        assert!(super::super::REVERSE[i].2, "Numeric to symbolic mismatch");
    }

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_registry_bijection_roundtrip_symbolic_to_numeric() {
        let i = kani::any::<usize>() % CODE_REGISTRY.len();
        assert!(
            super::super::name_checks(i).direct,
            "Every registered symbolic name must resolve to its numeric code"
        );
        assert!(super::super::REVERSE[i].2, "Numeric to symbolic mismatch");
        assert!(UNIQUE.1, "Each numeric code must appear exactly once");
    }

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_registry_bijection() {
        kani_registry_bijection_unique_symbolic();
        kani_registry_bijection_unique_numeric();
        kani_registry_bijection_roundtrip_symbolic_to_numeric();
    }

    #[kani::proof]
    #[kani::unwind(286)]
    fn kani_registry_nonzero() {
        assert_ne!(
            entry().numeric,
            0,
            "No diagnostic code may have numeric value 0x0000"
        );
        assert_eq!(numeric_to_symbolic(0), None);
    }
}
