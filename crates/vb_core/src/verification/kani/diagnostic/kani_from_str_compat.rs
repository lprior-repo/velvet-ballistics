#![forbid(unsafe_code)]

use crate::diagnostic::{
    CODE_REGISTRY, DiagnosticCode, DiagnosticCodeParseError, is_registered_numeric,
};

// Construct the five canonical bytes without invoking the formatting runtime.
// FromStr delegates these same bytes to this production decoder.
fn parse_e_code(code: u16) -> Result<DiagnosticCode, DiagnosticCodeParseError> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let [hi, lo] = code.to_be_bytes();
    let bytes = [
        b'E',
        HEX[usize::from(hi >> 4)],
        HEX[usize::from(hi & 15)],
        HEX[usize::from(lo >> 4)],
        HEX[usize::from(lo & 15)],
    ];
    DiagnosticCode::parse_bytes(&bytes)
}

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_from_str_backward_compat() {
        {
            // Every registered entry is reachable without a second registry traversal.
            let i = kani::any::<usize>() % CODE_REGISTRY.len();
            let code = CODE_REGISTRY[i].numeric;
            let result = parse_e_code(code);
            match result {
                Ok(parsed) => {
                    assert_eq!(
                        parsed.code(),
                        code,
                        "Parsed code must match the registry numeric value"
                    );
                }
                Err(_) => kani::assert(false, "registered code rejected by production from_str"),
            }
        }
    }

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_from_str_agrees_with_registry() {
        let raw: u16 = kani::any();
        let member = super::super::registered(raw);
        assert_eq!(crate::diagnostic::is_registered_numeric(raw), member);

        let result = parse_e_code(raw);
        if member {
            match result {
                Ok(parsed) => {
                    assert_eq!(parsed.code(), raw, "Registered code must parse to itself");
                }
                Err(_) => {
                    kani::assert(false, "registered code rejected by production from_str");
                }
            }
        } else {
            assert_eq!(
                result,
                Err(DiagnosticCodeParseError::UnsupportedCode),
                "Unregistered code {:04X} must be UnsupportedCode",
                raw
            );
        }
    }

    #[kani::proof]
    // A lookup scans at most 286 entries plus loop exit.
    #[kani::unwind(287)]
    fn kani_from_str_rejects_unsupported() {
        let unsupported = [
            0x0000u16, 0x0100, 0x010C, 0x0200, 0x0300, 0x030A, 0x0400, 0x040D, 0x0500, 0x0600,
            0x0604, 0x0900, 0x0F00, 0x1000, 0x1007, 0x1010, 0x1016, 0x1100, 0x1107, 0x1200, 0x1204,
            0x1300, 0x130F, 0x1310, 0x1400, 0x2000, 0x3000, 0x301C, 0x4000, 0xFFFF,
        ];
        {
            // One symbolic choice reaches every anchor without thirty nested scans.
            let code = &unsupported[kani::any::<usize>() % unsupported.len()];
            assert!(
                !is_registered_numeric(*code),
                "Anchor {:04X} became registered; refresh the anchor list",
                code
            );
            let result = parse_e_code(*code);
            assert_eq!(
                result,
                Err(DiagnosticCodeParseError::UnsupportedCode),
                "Code {:04X} should be unsupported",
                code
            );
        }
    }
}
