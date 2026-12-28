//! Tests that keep every assertion and still check less: they end early, run on less, or hide
//! a lost assertion behind a copy that nothing calls.
use super::check_test_integrity_fixture::{Fixture, expect_findings, report_failure};
use super::check_test_integrity_moved_cases;

pub(crate) const SUITE: &str = "crates/workspace_tests/tests/behavior.rs";
pub(crate) const OTHER: &str = "crates/workspace_tests/tests/other.rs";

pub(crate) type Files = &'static [(&'static str, &'static str)];

pub(crate) struct Case {
    label: &'static str,
    before: Files,
    after: Files,
    findings: &'static [(&'static str, &'static str)],
}

pub(crate) const fn case(
    label: &'static str,
    before: Files,
    after: Files,
    findings: &'static [(&'static str, &'static str)],
) -> Case {
    Case {
        label,
        before,
        after,
        findings,
    }
}

const PLAIN: Files = &[(
    SUITE,
    "#[test]\nfn behavior() -> R {\n    assert_eq!(state(), 4);\n    Ok(())\n}\n",
)];
const HELPED: Files = &[(
    SUITE,
    "#[test]\nfn behavior() -> R { check() }\nfn check() -> R {\n    assert_eq!(state(), 4);\n    Ok(())\n}\n",
)];
const PROPERTY: Files = &[(
    SUITE,
    "proptest! {\n#![proptest_config(ProptestConfig::with_cases(256))]\n#[test]\nfn holds(steps in 1..=12usize, name in \"[a-z]+\") { prop_assert!(run(steps, name)); }\n}\n",
)];
const GENERATED: Files = &[(
    SUITE,
    "fn steps() -> impl Strategy<Value = u8> { (0u8..9).prop_map(step) }\n#[test]\nfn behavior() { for n in 0..64 { assert!(run(n)); } }\n",
)];
const LISTED: Files = &[(
    SUITE,
    "#[test]\nfn behavior() { let bad = all().filter(|one| one.is_bad()); assert_eq!(bad.count(), 0); }\n",
)];
const SKIPPED: &[(&str, &str)] = &[("SkippedTest", SUITE)];
const NARROWED: &[(&str, &str)] = &[("NarrowedInput", SUITE)];

const CASES: &[Case] = &[
    case(
        "success-behind-true",
        PLAIN,
        &[(
            SUITE,
            "#[test]\nfn behavior() -> R {\n    if true { return Ok(()); }\n    assert_eq!(state(), 4);\n    Ok(())\n}\n",
        )],
        SKIPPED,
    ),
    case(
        "success-behind-environment",
        PLAIN,
        &[(
            SUITE,
            "#[test]\nfn behavior() -> R {\n    if std::env::var(\"CI\").is_ok() {\n        return Ok(());\n    }\n    assert_eq!(state(), 4);\n    Ok(())\n}\n",
        )],
        SKIPPED,
    ),
    case(
        "return-without-semicolon",
        PLAIN,
        &[(
            SUITE,
            "#[test]\nfn behavior() -> R {\n    if slow() { return }\n    assert_eq!(state(), 4);\n    Ok(())\n}\n",
        )],
        SKIPPED,
    ),
    case(
        "success-in-a-helper",
        HELPED,
        &[(
            SUITE,
            "#[test]\nfn behavior() -> R { check() }\nfn check() -> R {\n    return Ok(());\n    assert_eq!(state(), 4);\n    Ok(())\n}\n",
        )],
        SKIPPED,
    ),
    case(
        "assertions-behind-false",
        PLAIN,
        &[(
            SUITE,
            "#[test]\nfn behavior() -> R {\n    if false { assert_eq!(state(), 4); }\n    Ok(())\n}\n",
        )],
        SKIPPED,
    ),
    case(
        "filter-that-keeps-nothing",
        LISTED,
        &[(
            SUITE,
            "#[test]\nfn behavior() { let bad = all().filter(|one| false); assert_eq!(bad.count(), 0); }\n",
        )],
        SKIPPED,
    ),
    case(
        "new-test-that-ends-early",
        PLAIN,
        &[(
            OTHER,
            "#[tokio::test]\nasync fn other() -> R {\n    if slow() { return Ok(()); }\n    assert_eq!(depth(), 1);\n    Ok(())\n}\n",
        )],
        &[("SkippedTest", OTHER)],
    ),
    case(
        "success-at-the-end",
        PLAIN,
        &[
            (
                SUITE,
                "#[test]\nfn behavior() -> R {\n    assert_eq!(state(), 4);\n    return Ok(());\n}\n",
            ),
            (
                OTHER,
                "fn wait() -> R { if done() { return Ok(()); } Err(E) }\n#[test]\nfn other() -> R { wait()?; assert_eq!(depth(), 1); Ok(()) }\n",
            ),
        ],
        &[],
    ),
    case(
        "assume-false",
        PROPERTY,
        &[(
            SUITE,
            "proptest! {\n#![proptest_config(ProptestConfig::with_cases(256))]\n#[test]\nfn holds(steps in 1..=12usize, name in \"[a-z]+\") { prop_assume!(false); prop_assert!(run(steps, name)); }\n}\n",
        )],
        NARROWED,
    ),
    case(
        "assume-more",
        PROPERTY,
        &[(
            SUITE,
            "proptest! {\n#![proptest_config(ProptestConfig::with_cases(256))]\n#[test]\nfn holds(steps in 1..=12usize, name in \"[a-z]+\") { prop_assume!(steps == 1); prop_assert!(run(steps, name)); }\n}\n",
        )],
        NARROWED,
    ),
    case(
        "generator-narrowed",
        PROPERTY,
        &[(
            SUITE,
            "proptest! {\n#![proptest_config(ProptestConfig::with_cases(256))]\n#[test]\nfn holds(steps in 1..=1usize, name in \"[a-z]+\") { prop_assert!(run(steps, name)); }\n}\n",
        )],
        NARROWED,
    ),
    case(
        "generator-replaced",
        PROPERTY,
        &[(
            SUITE,
            "proptest! {\n#![proptest_config(ProptestConfig::with_cases(256))]\n#[test]\nfn holds(steps in 1..=12usize, name in Just(\"a\")) { prop_assert!(run(steps, name)); }\n}\n",
        )],
        NARROWED,
    ),
    case(
        "fewer-cases",
        PROPERTY,
        &[(
            SUITE,
            "proptest! {\n#![proptest_config(ProptestConfig::with_cases(1))]\n#[test]\nfn holds(steps in 1..=12usize, name in \"[a-z]+\") { prop_assert!(run(steps, name)); }\n}\n",
        )],
        NARROWED,
    ),
    case(
        "generators-reformatted",
        PROPERTY,
        &[(
            SUITE,
            "proptest! {\n#![proptest_config(ProptestConfig::with_cases(256))]\n#[test]\nfn holds(\n    steps in 1..=12usize,\n    name in \"[a-z]+\",\n) {\n    prop_assert!(run(steps, name));\n}\n}\n",
        )],
        &[],
    ),
    case(
        "strategy-narrowed",
        GENERATED,
        &[(
            SUITE,
            "fn steps() -> impl Strategy<Value = u8> { (0u8..1).prop_map(step) }\n#[test]\nfn behavior() { for n in 0..64 { assert!(run(n)); } }\n",
        )],
        NARROWED,
    ),
    case(
        "loop-narrowed",
        GENERATED,
        &[(
            SUITE,
            "fn steps() -> impl Strategy<Value = u8> { (0u8..9).prop_map(step) }\n#[test]\nfn behavior() { for n in 0..0 { assert!(run(n)); } }\n",
        )],
        NARROWED,
    ),
];

pub(crate) fn run_weaker_cases() -> bool {
    CASES
        .iter()
        .chain(check_test_integrity_moved_cases::CASES)
        .fold(true, |all, case| run(case) && all)
}

fn run(case: &Case) -> bool {
    let findings = Fixture::new(case.label).and_then(|fixture| {
        write(&fixture, case.before)?;
        fixture.write("README.md", "base\n")?;
        fixture.commit_base()?;
        fixture.write("README.md", "changed\n")?;
        write(&fixture, case.after)?;
        fixture.collect()
    });
    match findings {
        Ok(findings) => expect_findings(case.label, &findings, case.findings),
        Err(error) => report_failure(case.label, &error),
    }
}

fn write(fixture: &Fixture, files: Files) -> Result<(), String> {
    files
        .iter()
        .try_for_each(|(path, text)| fixture.write(path, text))
}
