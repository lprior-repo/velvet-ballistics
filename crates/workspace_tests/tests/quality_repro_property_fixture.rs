#![forbid(unsafe_code)]

fn active() -> bool {
    std::env::var("QUALITY_REPRO_MODE").as_deref() == Ok("recorded")
        && std::env::var("QUALITY_REPRO_REPLAY").as_deref() == Ok("1")
}

mod replayed {
    use proptest::prelude::*;
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]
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
    type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

    // Check the exact Cargo invocation and run this real libtest executable
    // instead of recursively building the workspace inside its own tests.
    const CARGO: &str = r#"#!/bin/sh
set -eu
if [ "$*" = 'metadata --locked --no-deps --format-version 1' ]; then
  echo '{"workspace_members":["pkg"],"packages":[{"id":"pkg","name":"velvet-ballistics-workspace-tests","targets":[{"name":"quality_repro_property_fixture","kind":["test"]}]}]}'
  exit 0
fi
[ "$#" = 9 ] && [ "$1 $2 $3 $4 $5 $6 $7 $9" = 'test --locked --package velvet-ballistics-workspace-tests --test quality_repro_property_fixture -- --exact' ] || exit 2
[ "$PROPTEST_DISABLE_FAILURE_PERSISTENCE" = 1 ]
[ "$PROPTEST_RNG_SEED" = 4804000000000001 ]
[ "$CARGO_TARGET_DIR" = "$PWD/target/quality-repro/property-build" ]
exec "$FIXTURE" "$8" --exact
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
        assert_eq!(output.status.code(), Some(code), "{report}");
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
        assert_eq!(report["case"], "x = 100");
        let path = report["repro"].as_str().ok_or("missing repro")?;
        let args = ["repro", "run", path];
        let saved = fs::read(root.join(path))?;
        assert_eq!(invoke(root, &args, 0)?["replay"]["reproduced"], true);
        shrink(root, &failure(), 2)?;
        assert_eq!(fs::read(root.join(path))?, saved);
        let mut stale: Value = serde_yaml::from_slice(&saved)?;
        stale["case"] = json!("x = 150");
        fs::write(root.join(path), serde_yaml::to_string(&stale)?)?;
        let mismatch = invoke(root, &args, 1)?;
        assert_eq!(mismatch["stage"], "case-replay");
        assert_eq!(mismatch["replayed_case"], "x = 100");
        Ok(())
    }

    #[test]
    fn reject_incidental_signatures_and_non_property_failures() -> Check {
        let dir = setup()?;
        let mut doc = failure();
        doc["signature"] = json!("incidental signature");
        assert_eq!(shrink(dir.path(), &doc, 1)?["replay"]["reproduced"], false);
        let mut plain = failure();
        plain["test"] = json!("sibling_signature_decoy");
        let err = shrink(dir.path(), &plain, 2)?;
        assert!(
            err["error"]
                .as_str()
                .is_some_and(|s| s.contains("minimal failing input"))
        );
        assert!(!dir.path().join("repros").exists());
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
            doc[field] = json!(value);
            shrink(dir.path(), &doc, 2)?;
        }
        assert!(!dir.path().join("repros").exists());
        Ok(())
    }
}
