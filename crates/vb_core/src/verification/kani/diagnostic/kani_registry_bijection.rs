#![forbid(unsafe_code)]

use crate::diagnostic::CODE_REGISTRY;

const fn count_numeric(value: u16) -> usize {
    let mut count = 0;
    let mut i = 0;
    while i < CODE_REGISTRY.len() {
        if CODE_REGISTRY[i].numeric == value {
            count += 1;
        }
        i += 1;
    }
    count
}

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_registry_bijection_unique_symbolic() {
        for i in 0..CODE_REGISTRY.len() {
            for j in (i + 1)..CODE_REGISTRY.len() {
                assert!(
                    CODE_REGISTRY[i].symbolic != CODE_REGISTRY[j].symbolic,
                    "Duplicate symbolic name detected"
                );
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_registry_bijection_unique_numeric() {
        for i in 0..CODE_REGISTRY.len() {
            for j in (i + 1)..CODE_REGISTRY.len() {
                assert!(
                    CODE_REGISTRY[i].numeric != CODE_REGISTRY[j].numeric,
                    "Duplicate numeric code detected"
                );
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_registry_bijection_roundtrip_symbolic_to_numeric() {
        for i in 0..CODE_REGISTRY.len() {
            let entry = &CODE_REGISTRY[i];
            let found = crate::diagnostic::symbolic_to_numeric(entry.symbolic);
            assert!(
                found.is_some(),
                "Every registered symbolic name must resolve"
            );
            assert_eq!(found, Some(entry.numeric), "Symbolic→numeric mismatch");

            let rev = super::super::kani_registry_bijection::count_numeric(entry.numeric);
            assert_eq!(rev, 1, "Each numeric code must appear exactly once");
        }
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_registry_bijection() {
        kani_registry_bijection_unique_symbolic();
        kani_registry_bijection_unique_numeric();
        kani_registry_bijection_roundtrip_symbolic_to_numeric();
    }

    #[kani::proof]
    #[kani::unwind(300)]
    fn kani_registry_nonzero() {
        for i in 0..CODE_REGISTRY.len() {
            assert!(
                CODE_REGISTRY[i].numeric != 0,
                "No diagnostic code may have numeric value 0x0000"
            );
        }
    }
}
