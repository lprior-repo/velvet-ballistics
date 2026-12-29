#![forbid(unsafe_code)]

use crate::diagnostic::{CODE_REGISTRY, CodeCategory, DiagnosticCode, category_from_numeric};

#[cfg(kani)]
mod harnesses {
    use super::*;

    // Each row evaluates both production paths on its own numeric input.
    // Select only after evaluation so CBMC never follows a symbolic string pointer.
    #[derive(Clone, Copy)]
    struct Check {
        expected: CodeCategory,
        direct: CodeCategory,
        typed: Option<CodeCategory>,
        raw: u16,
    }

    const fn check(i: usize) -> Check {
        let entry = CODE_REGISTRY[i];
        Check {
            expected: entry.category,
            direct: category_from_numeric(entry.numeric),
            typed: DiagnosticCode::new(entry.numeric).category(),
            raw: entry.numeric,
        }
    }

    fn row() -> Check {
        const CHECKS: [Check; CODE_REGISTRY.len()] = {
            let mut checks = [check(0); CODE_REGISTRY.len()];
            let mut i = 1;
            while i < checks.len() {
                checks[i] = check(i);
                i += 1;
            }
            checks
        };
        CHECKS[kani::any::<usize>() % CHECKS.len()]
    }

    #[kani::proof]
    fn kani_registry_category_match() {
        let c = row();
        assert_eq!(c.direct, c.expected, "registry category mismatch");
    }

    #[kani::proof]
    fn kani_diagnostic_code_category_match() {
        let c = row();
        assert_eq!(
            c.typed,
            Some(c.expected),
            "typed diagnostic category mismatch"
        );
    }

    #[kani::proof]
    fn kani_registry_schema_low_byte_nonzero() {
        let c = row();
        assert_eq!(c.direct, c.expected, "registry category mismatch");
        assert!(
            c.raw & 0xff != 0,
            "low byte must be non-zero (reserved for sentinel)"
        );
    }
}
