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

// Run both real lookups per registered input before symbolic selection. This
// avoids constructing a 285-way symbolic string pointer inside CBMC.
const REVERSE: [(bool, bool, bool); crate::diagnostic::CODE_REGISTRY.len()] = {
    use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode};
    let mut results = [(false, false, false); CODE_REGISTRY.len()];
    let mut i = 0;
    while i < CODE_REGISTRY.len() {
        let entry = CODE_REGISTRY[i];
        let dc = DiagnosticCode::new(entry.numeric);
        let pair = (dc.symbolic_code(), dc.symbolic_code());
        if let (Some(first), Some(second)) = pair {
            results[i] = (
                true,
                names_equal(first.as_str(), second.as_str()),
                names_equal(first.as_str(), entry.symbolic),
            );
        }
        i += 1;
    }
    results
};

const fn names_equal(a: &str, b: &str) -> bool {
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    while let ([x, xs @ ..], [y, ys @ ..]) = (left, right) {
        if *x != *y {
            return false;
        }
        left = xs;
        right = ys;
    }
    left.is_empty() && right.is_empty()
}

// Each entry is evaluated by Rust against the same production code used at
// runtime. Keep the assertions in Kani so mutations fail the selected proof,
// not compilation. No arbitrary string pointers enter symbolic byte scans.
struct NameChecks {
    constructed: bool,
    preserved: bool,
    registered: bool,
    direct: bool,
    numeric: bool,
    nonempty: bool,
    diagnostic_resolves: bool,
    diagnostic_roundtrip: bool,
    diagnostic_numeric: bool,
    diagnostic_name: bool,
}

const fn check_names<const N: usize>(start: usize) -> [NameChecks; N] {
    use crate::diagnostic::{
        CODE_REGISTRY, Diagnostic, SymbolicCode, is_registered_symbolic, symbolic_to_numeric,
    };
    let mut checks = [const {
        NameChecks {
            constructed: false,
            preserved: false,
            registered: false,
            direct: false,
            numeric: false,
            nonempty: false,
            diagnostic_resolves: false,
            diagnostic_roundtrip: false,
            diagnostic_numeric: false,
            diagnostic_name: false,
        }
    }; N];
    let mut i = 0;
    while i < N {
        let entry = CODE_REGISTRY[start + i];
        let c = &mut checks[i];
        c.direct = matches!(symbolic_to_numeric(entry.symbolic), Some(n) if n == entry.numeric);
        if let Some(sym) = SymbolicCode::from_static(entry.symbolic) {
            c.constructed = true;
            c.preserved = names_equal(sym.as_str(), entry.symbolic);
            c.nonempty = !sym.as_str().is_empty();
            c.registered = is_registered_symbolic(sym.as_str());
            c.numeric = matches!(sym.numeric_code(), Some(n) if n == entry.numeric)
                && matches!(sym.as_diagnostic_code(), Some(dc) if dc.code() == entry.numeric && dc.code() != 0);
            let (name, numeric) = Diagnostic::codes(sym);
            c.diagnostic_name = names_equal(name.as_str(), sym.as_str());
            c.diagnostic_numeric = numeric.code() == entry.numeric;
            if let Some(reversed) = numeric.symbolic_code() {
                c.diagnostic_resolves = true;
                c.diagnostic_roundtrip = names_equal(reversed.as_str(), sym.as_str());
            }
        }
        i += 1;
    }
    checks
}

// Separate const evaluations bound compiler work without dropping any rows.
const _: () = assert!(crate::diagnostic::CODE_REGISTRY.len() == 285);
fn name_checks(index: usize) -> &'static NameChecks {
    const FIRST: [NameChecks; 100] = check_names(0);
    const MIDDLE: [NameChecks; 100] = check_names(100);
    const LAST: [NameChecks; 85] = check_names(200);
    match index {
        0..=99 => &FIRST[index],
        100..=199 => &MIDDLE[index - 100],
        _ => &LAST[index - 200],
    }
}

// Membership oracle for arbitrary u16 inputs. This bitset is generated
// only from registry data, independently of the production lookup paths.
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

// Evaluate the name traversal on concrete registered inputs. For misses
// the proofs still call the real reverse lookup on an unconstrained u16.
const NUMERIC_CHECKS: [(bool, bool, bool); crate::diagnostic::CODE_REGISTRY.len()] = {
    use crate::diagnostic::{CODE_REGISTRY, DiagnosticCode, is_registered_numeric};
    let mut checks = [(false, false, false); CODE_REGISTRY.len()];
    let mut i = 0;
    while i < CODE_REGISTRY.len() {
        let raw = CODE_REGISTRY[i].numeric;
        if let Some(sym) = DiagnosticCode::new(raw).symbolic_code() {
            let mut entries = CODE_REGISTRY;
            while let [entry, rest @ ..] = entries {
                if names_equal(entry.symbolic, sym.as_str()) {
                    checks[i] = (
                        is_registered_numeric(raw),
                        entry.numeric == raw,
                        matches!(sym.numeric_code(),Some(code) if code==raw),
                    );
                    break;
                }
                entries = rest;
            }
        }
        i += 1;
    }
    checks
};
