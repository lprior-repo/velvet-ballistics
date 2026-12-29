use super::check_manifest;
use velvet_ballistics_workspace_tests::ensure;

const LIVE: &str = include_str!("../../../../vb_runtime/Cargo.toml");
const KANI: &str = "kani_support = { path = \"../kani_support\" }";

#[test]
fn only_the_reviewed_kani_target_and_empty_test_util_are_allowed() -> Result<(), String> {
    check_manifest(LIVE)?;
    for (original, replacement) in [
        ("cfg(kani)", "cfg(unix)"),
        ("cfg(kani)", "cfg(any(kani, test))"),
        (KANI, "kani_support = { path = \"../other\" }"),
        (
            KANI,
            "kani_support = { path = \"../kani_support\", optional = true }",
        ),
        (KANI, "other = { path = \"../kani_support\" }"),
        (KANI, ""),
        ("test-util = []", "test-util = [\"kani-trace-ring\"]"),
        ("test-util = []", "test-util-extra = []"),
        ("default = []", "default = [\"test-util\"]"),
    ] {
        ensure!(
            LIVE.contains(original),
            "missing mutation target {original}"
        )?;
        ensure!(
            check_manifest(&LIVE.replace(original, replacement)).is_err(),
            "accepted {replacement}"
        )?;
    }
    Ok(())
}

#[test]
fn extra_target_sections_and_dependencies_are_rejected() -> Result<(), String> {
    for addition in [
        "other = '1'",
        "[target.'cfg(kani)'.build-dependencies]\nother = '1'",
        "[target.'cfg(unix)'.dependencies]\nother = '1'",
    ] {
        ensure!(
            check_manifest(&format!("{LIVE}\n{addition}\n")).is_err(),
            "accepted {addition}"
        )?;
    }
    Ok(())
}

#[test]
fn kani_support_cannot_leak_into_normal_dependencies() -> Result<(), String> {
    for dependency in [
        KANI,
        "other = { package = 'kani_support', version = '1' }",
        "other = { path = '../kani_support' }",
    ] {
        let altered = LIVE.replace("[dependencies]", &format!("[dependencies]\n{dependency}"));
        ensure!(altered.parse::<toml::Table>().is_ok())?;
        ensure!(check_manifest(&altered).is_err(), "accepted {dependency}")?;
    }
    Ok(())
}
