use super::check_file;
use std::path::Path;
use velvet_ballistics_workspace_tests::ensure;

#[test]
fn test_util_is_not_a_verifier_or_a_general_feature_exemption() -> Result<(), String> {
    let path = Path::new("src/primitives/collect/helpers.rs");
    let guarded =
        r#"#[cfg(any(test, feature="test-util"))] fn restore_real_time_source_for_test() {}"#;
    check_file(path, guarded)?;
    ensure!(check_file(Path::new("src/lib.rs"), guarded).is_err())?;
    for altered in [
        guarded.replace("restore_real_time_source_for_test", "other"),
        guarded.replace("test-util", "kani-trace-ring"),
        guarded.replace("test,", "unix,"),
        guarded.replace("cfg(", "cfg_attr("),
        format!("{guarded}\n{guarded}"),
        format!("{guarded}\n#[cfg(feature=\"test-util\")] mod other;"),
        "#[cfg(all(kani, feature=\"test-util\"))] mod other;".to_owned(),
    ] {
        ensure!(check_file(path, &altered).is_err(), "accepted {altered}")?;
    }
    Ok(())
}

#[test]
fn trace_checks_still_require_kani_outside_tests() -> Result<(), String> {
    let path = Path::new("src/queries/outcome.rs");
    let source = include_str!("../../../../vb_runtime/src/queries/outcome.rs");
    check_file(path, source)?;
    for altered in [
        source.replace("all(kani,", "any(kani,"),
        source.replace("mod checks;", "mod other;"),
    ] {
        ensure!(check_file(path, &altered).is_err())?;
    }
    Ok(())
}

#[test]
fn only_the_kani_ask_module_can_include_the_reviewed_parent_path() -> Result<(), String> {
    let path = Path::new("src/shard/lifecycle/chunk_003_chunks/completion_taint_checks.rs");
    let source = include_str!(
        "../../../../vb_runtime/src/shard/lifecycle/chunk_003_chunks/completion_taint_checks.rs"
    );
    check_file(path, source)?;
    ensure!(check_file(Path::new("src/lib.rs"), source).is_err())?;
    for altered in [
        source.replace("#[cfg(kani)]", "#[cfg(test)]"),
        source.replace("kani_ask_answer_lifecycle.rs", "other.rs"),
        format!("{source}\ninclude!(\"../../../verification/kani/kani_ask_answer_lifecycle.rs\");"),
    ] {
        ensure!(check_file(path, &altered).is_err())?;
    }
    Ok(())
}

#[test]
fn reviewed_timer_cells_cannot_be_repurposed() -> Result<(), String> {
    let path = Path::new("src/shard/helpers/timer.rs");
    let source = include_str!("../../../../vb_runtime/src/shard/helpers/timer.rs");
    check_file(path, source)?;
    for name in ["TEST_WALL_CLOCK_MILLIS", "TEST_INSTANT"] {
        ensure!(check_file(path, &source.replace(name, "OTHER")).is_err())?;
    }
    Ok(())
}
