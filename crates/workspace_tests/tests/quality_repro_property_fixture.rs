#![forbid(unsafe_code)]

fn active() -> bool {
    std::env::var("QUALITY_REPRO_MODE").as_deref() == Ok("recorded")
        && std::env::var("QUALITY_REPRO_REPLAY").as_deref() == Ok("1")
}

mod replayed {
    use proptest::prelude::*;
    // One draw makes the selected seed observable, without depending on shrink limits.
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1))]
        #[test]
        fn seed_sensitive(x in any::<bool>()) {
            prop_assert!(!super::active() || !x, "seed-sensitive counterexample {x}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]
        #[test]
        fn round_trip(x in any::<u16>()) {
            prop_assert_eq!(u16::from_le_bytes(x.to_le_bytes()), x);
        }

        #[test]
        fn counterexample(x in 0u8..=255) {
            println!("incidental signature");
            prop_assert!(!super::active() || x < 100, "quality-repro fixture counterexample {x}");
        }
    }
}

#[test]
fn sibling_signature_decoy() {
    assert!(!active(), "quality-repro fixture counterexample 100");
}

#[cfg(unix)]
mod cli {
    use serde_json::{Value, json};
    use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};
    type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

    // Check the exact Cargo invocation and run this real libtest executable
    // instead of recursively building the workspace inside its own tests.
    const CARGO: &str = r#"#!/bin/sh
set -eu
if [ "$*" = 'metadata --locked --no-deps --format-version 1' ]; then
  echo '{"workspace_members":["pkg","lib"],"packages":[{"id":"pkg","name":"velvet-ballistics-workspace-tests","targets":[{"name":"quality_repro_property_fixture","kind":["test"]}]},{"id":"lib","name":"fixture-lib","targets":[{"name":"fixture_lib","kind":["lib"]},{"name":"only_bin","kind":["bin"]}]}]}'
  exit 0
fi
if [ "$#" = 8 ]; then
  [ "$1 $2 $3 $4 $5 $6 $8" = 'test --locked --package fixture-lib --lib -- --exact' ]
  selector=$7
else
  [ "$#" = 9 ] && [ "$1 $2 $3 $4 $5 $6 $7 $9" = 'test --locked --package velvet-ballistics-workspace-tests --test quality_repro_property_fixture -- --exact' ] || exit 2
  selector=$8
fi
[ "$PROPTEST_DISABLE_FAILURE_PERSISTENCE" = 1 ]
if [ "$selector" = 'replayed::seed_sensitive' ] && [ -f expected-seed ]; then
  read -r expected < expected-seed
  [ "$PROPTEST_RNG_SEED" = "$expected" ]
else
  [ "$PROPTEST_RNG_SEED" = 4804000000000001 ]
fi
[ "$CARGO_TARGET_DIR" = "$PWD/target/quality-repro/property-build" ]
exec "$FIXTURE" "$selector" --exact
"#;

    fn setup() -> Check<tempfile::TempDir> {
        let dir = tempfile::tempdir()?;
        let cargo = dir.path().join("cargo");
        fs::write(&cargo, CARGO)?;
        fs::set_permissions(cargo, fs::Permissions::from_mode(0o700))?;
        Ok(dir)
    }

    fn invoke(root: &Path, args: &[&str], code: i32) -> Check<Value> {
        let output = Command::new(env!("CARGO_BIN_EXE_quality-repro"))
            .current_dir(root)
            .args(args)
            .env("PATH", root)
            .env("FIXTURE", std::env::current_exe()?)
            .output()?;
        let report: Value = serde_json::from_slice(&output.stdout)?;
        try_assert_eq!(output.status.code(), Some(code), "{report}")?;
        Ok(report)
    }

    fn failure() -> Value {
        json!({"kind":"failure-record", "schema_version":1, "source":"property-test",
               "target":"quality_repro_property_fixture", "test":"replayed::counterexample",
               "seed":4_804_000_000_000_001_u64, "signature":"quality-repro fixture counterexample 100"})
    }

    fn shrink(root: &Path, doc: &Value, code: i32) -> Check<Value> {
        fs::write(root.join("failure.yaml"), serde_yaml::to_string(doc)?)?;
        invoke(
            root,
            &["repro", "shrink", "--failure", "failure.yaml"],
            code,
        )
    }

    #[test]
    fn property_shrink_run_no_clobber_and_stale_case() -> Check {
        let dir = setup()?;
        let root = dir.path();
        let report = shrink(root, &failure(), 0)?;
        try_assert_eq!(report.get("case").ok_or("missing case")?, "x = 100")?;
        let path = report
            .get("repro")
            .ok_or("missing repro")?
            .as_str()
            .ok_or("missing repro")?;
        let args = ["repro", "run", path];
        let saved = fs::read(root.join(path))?;
        try_assert_eq!(
            invoke(root, &args, 0)?
                .pointer("/replay/reproduced")
                .and_then(Value::as_bool),
            Some(true)
        )?;
        shrink(root, &failure(), 2)?;
        try_assert_eq!(fs::read(root.join(path))?, saved)?;
        let mut stale: Value = serde_yaml::from_slice(&saved)?;
        stale
            .as_object_mut()
            .ok_or("document")?
            .insert("case".into(), json!("x = 150"));
        fs::write(root.join(path), serde_yaml::to_string(&stale)?)?;
        let mismatch = invoke(root, &args, 1)?;
        try_assert_eq!(mismatch.get("stage").ok_or("missing stage")?, "case-replay")?;
        try_assert_eq!(
            mismatch
                .get("replayed_case")
                .ok_or("missing replayed_case")?,
            "x = 100"
        )?;
        Ok(())
    }

    #[test]
    fn workspace_library_is_selected_by_package_not_an_executable_name() -> Check {
        let dir = setup()?;
        let mut doc = failure();
        doc.as_object_mut()
            .ok_or("document")?
            .insert("package".into(), json!("fixture-lib"));
        doc.as_object_mut()
            .ok_or("document")?
            .insert("target".into(), json!("only_bin"));
        shrink(dir.path(), &doc, 2)?;
        doc.as_object_mut()
            .ok_or("document")?
            .insert("target".into(), json!("fixture_lib"));
        let report = shrink(dir.path(), &doc, 0)?;
        let path = report
            .get("repro")
            .ok_or("missing repro")?
            .as_str()
            .ok_or("missing library repro")?;
        let replay = invoke(dir.path(), &["repro", "run", path], 0)?;
        try_assert_eq!(
            replay.get("package").ok_or("missing package")?,
            "fixture-lib"
        )?;
        try_assert_eq!(replay.get("target").ok_or("missing target")?, "fixture_lib")?;
        Ok(())
    }

    #[test]
    fn same_selector_replays_only_the_failing_seed() -> Check {
        let dir = setup()?;
        let root = dir.path();
        let mut doc = failure();
        let fields = doc.as_object_mut().ok_or("document")?;
        fields.insert("test".into(), json!("replayed::seed_sensitive"));
        fields.insert(
            "signature".into(),
            json!("seed-sensitive counterexample true"),
        );

        let passed = shrink(root, &doc, 1)?;
        try_assert_eq!(passed.get("stage"), Some(&json!("original-replay")))?;
        try_assert_eq!(passed.pointer("/replay/exit_code"), Some(&json!(0)))?;
        try_assert_eq!(passed.pointer("/replay/reproduced"), Some(&json!(false)))?;
        ensure!(
            passed
                .pointer("/replay/output_tail")
                .and_then(Value::as_str)
                .is_some_and(|log| log.contains("test replayed::seed_sensitive ... ok"))
        )?;
        ensure!(!root.join("repros").exists())?;

        doc.as_object_mut()
            .ok_or("document")?
            .insert("seed".into(), json!(3));
        fs::write(root.join("expected-seed"), "3\n")?;
        let failed = shrink(root, &doc, 0)?;
        try_assert_eq!(failed.get("case"), Some(&json!("x = true")))?;
        let path = failed
            .get("repro")
            .and_then(Value::as_str)
            .ok_or("missing repro")?;
        let replay = invoke(root, &["repro", "run", path], 0)?;
        try_assert_eq!(replay.get("seed"), Some(&json!(3)))?;
        try_assert_eq!(replay.pointer("/replay/reproduced"), Some(&json!(true)))?;
        Ok(())
    }

    #[test]
    fn passing_property_with_matching_output_is_not_a_failure_witness() -> Check {
        let dir = setup()?;
        let mut doc = failure();
        let fields = doc.as_object_mut().ok_or("document")?;
        fields.insert("test".into(), json!("replayed::round_trip"));
        fields.insert("signature".into(), json!("replayed::round_trip"));
        let report = shrink(dir.path(), &doc, 1)?;
        try_assert_eq!(report.get("stage"), Some(&json!("original-replay")))?;
        try_assert_eq!(report.pointer("/replay/exit_code"), Some(&json!(0)))?;
        try_assert_eq!(report.pointer("/replay/reproduced"), Some(&json!(false)))?;
        ensure!(
            report
                .pointer("/replay/output_tail")
                .and_then(Value::as_str)
                .is_some_and(|log| log.contains("test replayed::round_trip ... ok"))
        )?;
        ensure!(!dir.path().join("repros").exists())?;
        Ok(())
    }

    #[test]
    fn reject_incidental_signatures_and_non_property_failures() -> Check {
        let dir = setup()?;
        let mut doc = failure();
        doc.as_object_mut()
            .ok_or("document")?
            .insert("signature".into(), json!("incidental signature"));
        try_assert_eq!(
            shrink(dir.path(), &doc, 1)?
                .pointer("/replay/reproduced")
                .and_then(Value::as_bool),
            Some(false)
        )?;
        let mut absent = failure();
        absent
            .as_object_mut()
            .ok_or("document")?
            .insert("test".into(), json!("replayed::not_present"));
        try_assert_eq!(
            shrink(dir.path(), &absent, 1)?
                .pointer("/replay/exit_code")
                .and_then(Value::as_u64),
            Some(0)
        )?;
        let mut plain = failure();
        plain
            .as_object_mut()
            .ok_or("document")?
            .insert("test".into(), json!("sibling_signature_decoy"));
        let err = shrink(dir.path(), &plain, 2)?;
        ensure!(
            err.get("error")
                .ok_or("missing error")?
                .as_str()
                .is_some_and(|s| s.contains("minimal failing input"))
        )?;
        ensure!(!dir.path().join("repros").exists())?;
        Ok(())
    }

    #[test]
    fn reject_untrusted_selectors_and_cross_source_fields() -> Check {
        let dir = setup()?;
        for (field, value) in [
            ("package", "foreign"),
            ("target", "missing"),
            ("test", "--ignored"),
            ("test", "x;echo"),
            ("target", "../other"),
            ("command", "run"),
            ("case", "x"),
            ("input", "f"),
            ("db", "db"),
        ] {
            let mut doc = failure();
            doc.as_object_mut()
                .ok_or("document")?
                .insert(field.into(), json!(value));
            shrink(dir.path(), &doc, 2)?;
        }
        ensure!(!dir.path().join("repros").exists())?;
        Ok(())
    }
}
