use super::check_test_integrity_fixture::{Fixture, expect_findings, report_failure};

const TESTS: &str = "crates/vb_runtime/src/shard/lease_tests.rs";
const INLINE: &str = "crates/vb_runtime/src/shard/lease.rs";
const SUITE: &str = "crates/workspace_tests/tests/behavior.rs";

struct Case {
    label: &'static str,
    path: &'static str,
    before: &'static str,
    after: &'static str,
    kinds: &'static [&'static str],
}

const fn case(
    label: &'static str,
    path: &'static str,
    before: &'static str,
    after: &'static str,
    kinds: &'static [&'static str],
) -> Case {
    Case {
        label,
        path,
        before,
        after,
        kinds,
    }
}

const CASES: &[Case] = &[
    case(
        "nested-cfg-inline",
        INLINE,
        "",
        "#[cfg_attr(test, cfg(any()))]\n",
        &["ConditionalTest"],
    ),
    case(
        "split-ignore-named",
        TESTS,
        "",
        "#[\n ignore\n]\n",
        &["IgnoredOrSkippedTest"],
    ),
    case(
        "ignore-in-named-test-file",
        TESTS,
        "",
        "#[ignore]\n",
        &["IgnoredOrSkippedTest"],
    ),
    case(
        "ignore-in-inline-module",
        INLINE,
        "",
        "#[ignore]\n",
        &["IgnoredOrSkippedTest"],
    ),
    case(
        "cfg-disables-test",
        SUITE,
        "",
        "#[cfg(any())]\n",
        &["ConditionalTest"],
    ),
    case(
        "cfg-that-test-builds-meet",
        SUITE,
        "",
        "#[cfg(not(kani))]\n",
        &[],
    ),
    case(
        "cfg-disables-inline-test",
        INLINE,
        "",
        "#[cfg(feature = \"slow\")]\n",
        &["ConditionalTest"],
    ),
];

const BODIES: &[Case] = &[
    case(
        "snapshot-value-inline",
        INLINE,
        "assert_snapshot!(state(), @\"ready\");",
        "assert_snapshot!(state(), @\"done\");",
        &["ChangedExpectation"],
    ),
    case(
        "ensure-removed",
        TESTS,
        "ensure!(run_is_done(), \"lost run\")?;",
        "",
        &["RemovedAssertion"],
    ),
    case(
        "assert-removed-inline",
        INLINE,
        "assert!(run_is_done());",
        "",
        &["RemovedAssertion"],
    ),
    case(
        "prop-assert-removed",
        SUITE,
        "prop_assert!(run_is_done());",
        "",
        &["RemovedAssertion"],
    ),
    case(
        "check-macro-removed",
        SUITE,
        "check_condition!(run_is_done(), \"lost\");",
        "",
        &["RemovedAssertion"],
    ),
    case(
        "helper-removed",
        SUITE,
        "ensure_equal(state(), 4, \"state\")?;",
        "",
        &["RemovedAssertion"],
    ),
    case(
        "assert-made-trivial",
        SUITE,
        "assert!(run_is_done());",
        "assert!(true);",
        &["RemovedAssertion"],
    ),
    case(
        "expected-value",
        SUITE,
        "assert_eq!(state(), 4);",
        "assert_eq!(state(), 5);",
        &["ChangedExpectation"],
    ),
    case(
        "expected-value-inline",
        INLINE,
        "assert_eq!(state(), 4);",
        "assert_eq!(state(), 5);",
        &["ChangedExpectation"],
    ),
    case(
        "expected-value-ensure",
        TESTS,
        "ensure!(state() == 4, \"x\");",
        "ensure!(state() == 5, \"x\");",
        &["ChangedExpectation"],
    ),
    case(
        "expected-value-char",
        SUITE,
        "assert_eq!(state(), 'a');",
        "assert_eq!(state(), 'b');",
        &["ChangedExpectation"],
    ),
    case(
        "expected-value-split-lines",
        SUITE,
        "assert_eq!(\n        state(),\n        4\n    );",
        "assert_eq!(\n        state(),\n        5\n    );",
        &["ChangedExpectation"],
    ),
    case(
        "assertion-reformatted",
        SUITE,
        "assert_eq!(state(), 4);",
        "assert_eq!(\n        state(),\n        4,\n        \"state\"\n    );",
        &[],
    ),
    case(
        "assertion-restated",
        TESTS,
        "ensure!(state() == 4, \"x\");",
        "assert_eq!(state(), 4);",
        &[],
    ),
    case(
        "assertion-added",
        TESTS,
        "ensure!(run_is_done(), \"x\");",
        "ensure!(run_is_done(), \"x\"); assert_eq!(state(), 4);",
        &[],
    ),
    case(
        "doc-no-run",
        SUITE,
        "",
        "/// ```no_run\n",
        &["CompileOnlyReplacement"],
    ),
    case(
        "no-run-in-a-name",
        SUITE,
        "",
        "let probe_leaves_no_run_visible = 4;",
        &[],
    ),
    case(
        "return-in-production",
        "crates/vb_runtime/src/shard/plain.rs",
        "",
        "",
        &[],
    ),
];

pub(crate) fn run_compare_cases() -> bool {
    let attributes = CASES.iter().fold(true, |all, case| {
        let text = |extra: &str| file(case.path, extra, "assert_eq!(2 + 2, 4);", "");
        run(case, &text(case.before), &text(case.after)) && all
    });
    let bodies = BODIES.iter().fold(true, |all, case| {
        let production = if case.label == "return-in-production" {
            "return;"
        } else {
            ""
        };
        let before = file(case.path, "", case.before, "");
        run(case, &before, &file(case.path, "", case.after, production)) && all
    });
    let moved = run_moved_case("assertion-moved") & matrix::run_assertion_matrix();
    attributes && bodies && moved && run_untracked_case("untracked-ignore")
}

fn file(path: &str, attribute: &str, body: &str, production: &str) -> String {
    let test = format!("#[test]\n{attribute}fn behavior() {{\n    {body}\n}}\n");
    let inline = path.ends_with("lease.rs") || path.ends_with("plain.rs");
    if inline {
        format!("fn production() {{\n    {production}\n}}\n#[cfg(test)]\nmod checks {{\n{test}}}\n")
    } else {
        test
    }
}

fn run(case: &Case, before: &str, after: &str) -> bool {
    let findings = Fixture::new(case.label).and_then(|fixture| {
        fixture.write(case.path, before)?;
        fixture.commit_base()?;
        fixture.write("README.md", "changed\n")?;
        fixture.write("notes.rs", "// new\n")?;
        fixture.write(case.path, after)?;
        fixture.collect()
    });
    let expected = case
        .kinds
        .iter()
        .map(|kind| (*kind, case.path))
        .collect::<Vec<_>>();
    match findings {
        Ok(findings) => expect_findings(case.label, &findings, &expected),
        Err(error) => report_failure(case.label, &error),
    }
}

fn run_moved_case(label: &str) -> bool {
    let other = "crates/vb_runtime/src/shard/queue_tests.rs";
    let body = "ensure!(run_is_done(), \"lost run\");";
    let findings = Fixture::new(label).and_then(|fixture| {
        fixture.write(
            TESTS,
            &file(TESTS, "", &format!("{body} assert_eq!(state(), 4);"), ""),
        )?;
        fixture.write(other, &file(other, "", "assert_eq!(depth(), 1);", ""))?;
        fixture.commit_base()?;
        fixture.write(TESTS, &file(TESTS, "", "assert_eq!(state(), 4);", ""))?;
        fixture.write(
            other,
            &file(other, "", &format!("assert_eq!(depth(), 1); {body}"), ""),
        )?;
        fixture.collect()
    });
    match findings {
        Ok(findings) => expect_findings(label, &findings, &[]),
        Err(error) => report_failure(label, &error),
    }
}

fn run_untracked_case(label: &str) -> bool {
    let findings = Fixture::new(label).and_then(|fixture| {
        fixture.write("README.md", "base\n")?;
        fixture.commit_base()?;
        fixture.write(
            TESTS,
            &file(TESTS, "#[ignore]\n", "assert_eq!(state(), 4);", ""),
        )?;
        fixture.collect()
    });
    match findings {
        Ok(findings) => expect_findings(label, &findings, &[("IgnoredOrSkippedTest", TESTS)]),
        Err(error) => report_failure(label, &error),
    }
}

#[path = "check_test_integrity_matrix.rs"]
mod matrix;
