#![forbid(unsafe_code)]

#[cfg(kani)]
mod harnesses {
    use crate::diagnostic::{CODE_REGISTRY, CodeEntry, numeric_to_symbolic, symbolic_to_numeric};

    // Each entry is reachable. Independent calls cover every ordered pair,
    // including the last entry, without expanding a quadratic nested loop.
    fn entry() -> &'static CodeEntry {
        &CODE_REGISTRY[kani::any::<usize>() % CODE_REGISTRY.len()]
    }

    // The production lookups visit at most 286 entries plus loop exit.
    // The same bound covers all shorter symbolic-name byte comparisons.
    const _: () = assert!(CODE_REGISTRY.len() == 286);

    #[kani::proof]
    #[kani::unwind(287)]
    fn kani_registry_bijection_unique_symbolic() {
        let a = entry();
        let b = entry();
        if !core::ptr::eq(a, b) {
            assert_ne!(a.symbolic, b.symbolic, "Duplicate symbolic name detected");
        }
        assert_eq!(symbolic_to_numeric(a.symbolic), Some(a.numeric));
    }

    #[kani::proof]
    #[kani::unwind(287)]
    fn kani_registry_bijection_unique_numeric() {
        let a = entry();
        let b = entry();
        if !core::ptr::eq(a, b) {
            assert_ne!(a.numeric, b.numeric, "Duplicate numeric code detected");
        }
        assert_eq!(numeric_to_symbolic(a.numeric), Some(a.symbolic));
    }

    #[kani::proof]
    #[kani::unwind(287)]
    fn kani_registry_bijection_roundtrip_symbolic_to_numeric() {
        let a = entry();
        let found = symbolic_to_numeric(a.symbolic);
        assert!(
            found.is_some(),
            "Every registered symbolic name must resolve"
        );
        assert_eq!(found, Some(a.numeric), "Symbolic to numeric mismatch");
        assert_eq!(numeric_to_symbolic(a.numeric), Some(a.symbolic));
        // Existence follows from a itself. Any other occurrence must be a.
        let b = entry();
        if b.numeric == a.numeric {
            assert!(
                core::ptr::eq(a, b),
                "Each numeric code must appear exactly once"
            );
        }
    }

    #[kani::proof]
    #[kani::unwind(287)]
    fn kani_registry_bijection() {
        kani_registry_bijection_unique_symbolic();
        kani_registry_bijection_unique_numeric();
        kani_registry_bijection_roundtrip_symbolic_to_numeric();
    }

    #[kani::proof]
    fn kani_registry_nonzero() {
        const NUMBERS: [u16; CODE_REGISTRY.len()] = {
            let mut values = [0; CODE_REGISTRY.len()];
            let mut i = 0;
            while i < values.len() {
                values[i] = CODE_REGISTRY[i].numeric;
                i += 1;
            }
            values
        };
        let i = kani::any::<usize>() % NUMBERS.len();
        assert_ne!(
            NUMBERS[i], 0,
            "No diagnostic code may have numeric value 0x0000"
        );
        assert!(const { numeric_to_symbolic(0).is_none() });
    }
}
