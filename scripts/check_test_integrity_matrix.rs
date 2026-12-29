use super::{INLINE, TESTS, case, file, run};

pub(super) fn run_assertion_matrix() -> bool {
    let mut passed = true;
    for path in [INLINE, TESTS] {
        for (label, body) in [
            ("remove-ensure", "ensure!(state() == 4, \"wrong state\");"),
            ("remove-assert", "assert!(state() == 4);"),
            ("remove-prop-assert", "prop_assert!(state() == 4);"),
        ] {
            let removal = case(label, path, body, "", &["RemovedAssertion"]);
            passed &= run(&removal, &file(path, "", body, ""), &file(path, "", "", ""));
            let changed = case("alter-value", path, body, "", &["ChangedExpectation"]);
            passed &= run(
                &changed,
                &file(path, "", body, ""),
                &file(path, "", &body.replace('4', "5"), ""),
            );
        }
    }
    passed
}
