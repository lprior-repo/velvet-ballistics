#![forbid(unsafe_code)]

pub mod kani_determinism;
pub mod kani_diagnostic_arbitrary;
pub mod kani_diagnostic_constructor;
pub mod kani_from_str_compat;
pub mod kani_is_supported_code;
pub mod kani_registry_bijection;
pub mod kani_registry_category;
pub mod kani_reverse_lookup;
pub mod kani_serde_roundtrip;
pub mod kani_span_try_new;
pub mod kani_symbolic_code_validation;
pub mod kani_zero_alloc;

// Independent membership oracle for all u16 values, including gaps.
fn registered(raw: u16) -> bool {
    const MEMBERS: [u64; 1024] = {
        let mut bits = [0; 1024];
        let mut entries = crate::diagnostic::CODE_REGISTRY;
        while let [entry, rest @ ..] = entries {
            bits[(entry.numeric >> 6) as usize] |= 1u64 << (entry.numeric & 63);
            entries = rest;
        }
        bits
    };
    MEMBERS[usize::from(raw >> 6)] & (1u64 << (raw & 63)) != 0
}
