#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, is_registered_numeric, is_supported_code};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_is_supported_code_all_constants() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let code = CODE_REGISTRY[i].numeric;
            assert!(
                is_supported_code(code),
                "Every registry entry's numeric code must be accepted by is_supported_code"
            );
        }
    }

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_is_supported_code_matches_registry() {
        let raw: u16 = kani::any();
        let mut found = false;
        for entry in CODE_REGISTRY {
            if entry.numeric == raw {
                found = true;
            }
        }
        assert_eq!(
            is_supported_code(raw),
            found,
            "is_supported_code must agree with the production registry"
        );
        assert_eq!(
            found,
            is_registered_numeric(raw),
            "harness scan must agree with production is_registered_numeric"
        );
    }

    #[kani::proof]
    // A lookup scans at most 285 entries plus loop exit.
    #[kani::unwind(286)]
    fn kani_is_supported_code_boundary_anchors() {
        assert!(const { is_supported_code(0x0101) });
        assert!(const { is_supported_code(0x010B) });
        assert!(const { is_supported_code(0x0201) });
        assert!(const { is_supported_code(0x0205) });
        assert!(const { is_supported_code(0x0301) });
        assert!(const { is_supported_code(0x0309) });
        assert!(const { is_supported_code(0x0401) });
        assert!(const { is_supported_code(0x040C) });
        assert!(const { is_supported_code(0x0501) });
        assert!(const { is_supported_code(0x0513) });
        assert!(const { is_supported_code(0x0601) });
        assert!(const { is_supported_code(0x0603) });
        assert!(const { is_supported_code(0x1001) });
        assert!(const { is_supported_code(0x3001) });
        assert!(const { is_supported_code(0x300F) });
        assert!(const { is_supported_code(0x3024) });
        assert!(const { is_supported_code(0x3201) });
        assert!(const { is_supported_code(0x3301) });
        assert!(const { is_supported_code(0x4001) });
        assert!(const { is_supported_code(0x4032) });

        assert!(const { !is_supported_code(0x0000) });
        assert!(const { !is_supported_code(0x0100) });
        assert!(const { !is_supported_code(0x010C) });
        assert!(const { !is_supported_code(0x0200) });
        assert!(const { !is_supported_code(0x0206) });
        assert!(const { !is_supported_code(0x3000) });
        assert!(const { !is_supported_code(0x301C) });
        assert!(const { !is_supported_code(0xFFFF) });
    }
}
