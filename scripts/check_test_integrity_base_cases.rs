//! The base is the merge base with origin/main, whatever state the checkout is in.
use super::check_test_integrity_fixture::{BASE_TEXT, Fixture, report_failure};

const DELETED: &str = "crates/workspace_tests/tests/behavior.rs";
const MAIN: &str = "refs/remotes/origin/main";

pub(crate) fn run_base_cases() -> bool {
    let cases: [(&str, Result<i32, ()>, fn(&Fixture) -> Result<(), String>); 5] = [
        ("base-clean-branch", Ok(1), |fixture| {
            deleted_after_main(fixture)
        }),
        ("base-dirty-branch", Ok(1), |fixture| {
            deleted_after_main(fixture)?;
            fixture.write("README.md", "an unrelated edit\n")
        }),
        ("base-no-origin", Err(()), |fixture| {
            fixture.remove(DELETED)?;
            fixture.commit_base()
        }),
        ("base-already-pushed", Err(()), |fixture| {
            fixture.remove(DELETED)?;
            fixture.commit_base()?;
            fixture.git(&["update-ref", MAIN, "HEAD"])
        }),
        ("base-pushed-and-dirty", Err(()), |fixture| {
            fixture.remove(DELETED)?;
            fixture.commit_base()?;
            fixture.git(&["update-ref", MAIN, "HEAD"])?;
            fixture.write("README.md", "an unrelated edit\n")
        }),
    ];
    let named = cases
        .into_iter()
        .fold(true, |all, (label, expected, change)| {
            run(label, expected, change) && all
        });
    named && run_empty_diff("base-empty-diff")
}

fn deleted_after_main(fixture: &Fixture) -> Result<(), String> {
    fixture.git(&["update-ref", MAIN, "HEAD"])?;
    fixture.remove(DELETED)?;
    fixture.commit_base()
}

fn started(label: &str) -> Result<Fixture, String> {
    let fixture = Fixture::new(label)?;
    fixture.write(DELETED, BASE_TEXT)?;
    fixture.write("README.md", "base\n")?;
    fixture.commit_base()?;
    Ok(fixture)
}

fn run(label: &str, expected: Result<i32, ()>, change: fn(&Fixture) -> Result<(), String>) -> bool {
    let fixture = match started(label).and_then(|fixture| change(&fixture).map(|()| fixture)) {
        Ok(fixture) => fixture,
        Err(error) => return report_failure(label, &error),
    };
    report(label, expected, fixture.check_default())
}

/// `--base HEAD` on a clean tree compares nothing, which is not a pass.
fn run_empty_diff(label: &str) -> bool {
    match started(label) {
        Ok(fixture) => report(label, Err(()), fixture.check()),
        Err(error) => report_failure(label, &error),
    }
}

fn report(label: &str, expected: Result<i32, ()>, actual: Result<i32, String>) -> bool {
    let passed = actual.as_ref().map(|code| *code).map_err(|_| ()) == expected;
    let word = if passed { "PASS" } else { "FAIL" };
    println!("SelfTest:{label}: {word} expected={expected:?} actual={actual:?}");
    passed
}
