#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, is_registered_numeric, is_supported_code};

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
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
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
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
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_is_supported_code_boundary_anchors() {
        assert!(is_supported_code(0x0101));
        assert!(is_supported_code(0x010B));
        assert!(is_supported_code(0x0201));
        assert!(is_supported_code(0x0205));
        assert!(is_supported_code(0x0301));
        assert!(is_supported_code(0x0309));
        assert!(is_supported_code(0x0401));
        assert!(is_supported_code(0x040C));
        assert!(is_supported_code(0x0501));
        assert!(is_supported_code(0x0513));
        assert!(is_supported_code(0x0601));
        assert!(is_supported_code(0x0603));
        assert!(is_supported_code(0x1001));
        assert!(is_supported_code(0x3001));
        assert!(is_supported_code(0x300F));
        assert!(is_supported_code(0x3024));
        assert!(is_supported_code(0x3201));
        assert!(is_supported_code(0x3301));
        assert!(is_supported_code(0x4001));
        assert!(is_supported_code(0x4032));

        assert!(!is_supported_code(0x0000));
        assert!(!is_supported_code(0x0100));
        assert!(!is_supported_code(0x010C));
        assert!(!is_supported_code(0x0200));
        assert!(!is_supported_code(0x0206));
        assert!(!is_supported_code(0x3000));
        assert!(!is_supported_code(0x301C));
        assert!(!is_supported_code(0xFFFF));
    }
}
