#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::{
    error::Error,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

const RECORDED_SEED: u64 = 4_804_000_000_000_001;
const WRONG_SEED: u64 = 29;
const DEFAULT_PACKAGE: &str = "velvet-ballistics-workspace-tests";
const TARGET: &str = "quality_repro_property_fixture";
const TEST: &str = "replayed::counterexample";
const PLAIN_TEST: &str = "plain::bounded";
const DECOY_TEST: &str = "sibling_signature_decoy";
const SIGNATURE: &str = "quality-repro fixture counterexample 100";
const PLAIN_SIGNATURE: &str = "plain bounded counterexample 100";
const BOGUS_SIGNATURE: &str = "quality-repro fixture counterexample 9";
const RECORDED_CASE: &str = "x = 100";
const STALE_CASE: &str = "x = 150";
const VB_PACKAGE: &str = "vb_yaml";
const VB_TARGET: &str = "vb_yaml";
const VB_TEST: &str = "quality_repro_lib_fixture::counterexample";
const VB_SIGNATURE: &str = "vb-yaml lib fixture counterexample 100";
const INCIDENTAL_TEST: &str = "incidental::signature_in_stdout";
const PASSING_TEST: &str = "passing::always";
const PASSING_SIGNATURE: &str = "passing 255";

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn workspace_root() -> TestResult<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| -> Box<dyn Error> { "workspace root missing".into() })
}

struct IsolatedRoot {
    root: PathBuf,
    _keep: TempDir,
}

fn isolated_root() -> TestResult<IsolatedRoot> {
    let workspace = workspace_root()?;
    let keep = tempfile::Builder::new()
        .prefix("quality-repro-cli-")
        .tempdir_in(workspace.join("target"))?;
    let root = keep.path().to_path_buf();
    for (link, target) in [
        ("crates", workspace.join("crates")),
        ("target", workspace.join("target")),
    ] {
        std::os::unix::fs::symlink(&target, root.join(link))?;
    }
    Ok(IsolatedRoot { root, _keep: keep })
}

fn run_cli(root: &Path, args: &[&str]) -> TestResult<(i32, Value)> {
    let output = Command::new(env!("CARGO_BIN_EXE_quality-repro"))
        .args(args)
        .current_dir(root)
        .env_remove("PROPTEST_RNG_SEED")
        .env_remove("QUALITY_REPRO_MODE")
        .output()?;
    let code = output.status.code().ok_or("quality-repro died by signal")?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let report: Value = serde_json::from_str(stdout.trim())?;
    Ok((code, report))
}

fn write_failure_record(
    path: &Path,
    package: Option<&str>,
    target: &str,
    test: &str,
    seed: u64,
    signature: &str,
) -> TestResult<()> {
    let mut doc = json!({
        "kind": "failure-record",
        "schema_version": 1,
        "source": "property-test",
        "signature": signature,
        "target": target,
        "test": test,
        "seed": seed,
    });
    if let Some(package) = package {
        doc["package"] = json!(package);
    }
    fs::write(path, serde_yaml::to_string(&doc)?)?;
    Ok(())
}

fn write_repro_document(
    path: &Path,
    package: Option<&str>,
    target: &str,
    test: &str,
    seed: u64,
    case: &str,
    signature: &str,
) -> TestResult<()> {
    let mut doc = json!({
        "kind": "repro",
        "schema_version": 1,
        "source": "property-test",
        "signature": signature,
        "target": target,
        "test": test,
        "seed": seed,
        "case": case,
    });
    if let Some(package) = package {
        doc["package"] = json!(package);
    }
    fs::write(path, serde_yaml::to_string(&doc)?)?;
    Ok(())
}

const MAX_NAME_BYTES: usize = 255;
const REPRO_NAME_BUDGET: usize = MAX_NAME_BYTES.saturating_sub(".yaml".len());

fn sanitize_identity(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn hash_suffix(text: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_BYTES
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn expected_repro_name(package: &str, target: &str, kind: &str, test: &str, seed: u64) -> String {
    let sanitized = sanitize_identity(test);
    let identity = format!("{package}\0{target}\0{kind}\0{test}\0{seed}");
    let digest = hash_suffix(&identity);
    let base = format!("property-{package}-{target}-{kind}-{sanitized}_{seed}");
    let full = format!("{base}_{digest}");
    if full.len() <= REPRO_NAME_BUDGET && valid_name(&full) {
        return full;
    }
    let prefix_len = REPRO_NAME_BUDGET.saturating_sub(1).saturating_sub(digest.len());
    let prefix: String = base.chars().take(prefix_len).collect();
    let candidate = format!("{prefix}_{digest}");
    assert!(
        candidate.len() <= REPRO_NAME_BUDGET && valid_name(&candidate),
        "expected repro name exceeds budget: {candidate}"
    );
    candidate
}

fn shown(path: &Path) -> TestResult<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| -> Box<dyn Error> { "non-utf8 path".into() })
}

struct ReproGuard {
    path: PathBuf,
    owned: bool,
}

impl ReproGuard {
    fn at(root: &Path, name: &str) -> Self {
        Self {
            path: root.join("repros").join(format!("{name}.yaml")),
            owned: false,
        }
    }

    fn claim_after_proof(&mut self, report: &Value) -> TestResult<()> {
        let expected = self
            .path
            .file_name()
            .and_then(OsStr::to_str)
            .map(|file| format!("repros/{file}"));
        assert_eq!(
            report["repro"].as_str(),
            expected.as_deref(),
            "shrink report must name the exact artifact: {report}"
        );
        assert!(
            self.path.is_file(),
            "claimed repro missing on disk: {}",
            self.path.display()
        );
        self.owned = true;
        Ok(())
    }
}

impl Drop for ReproGuard {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        let _ = fs::remove_file(&self.path);
        if let Some(parent) = self.path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

#[test]
fn shrink_preserves_minimized_case_and_run_validates_it() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;
    let name = expected_repro_name(DEFAULT_PACKAGE, TARGET, "test", TEST, RECORDED_SEED);
    let mut guard = ReproGuard::at(root, &name);
    assert!(!guard.path.exists(), "isolated root must start without the repro");

    let failure = directory.path().join("failure.yaml");
    write_failure_record(&failure, None, TARGET, TEST, RECORDED_SEED, SIGNATURE)?;
    let failure = shown(&failure)?;

    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", failure.as_str()])?;
    assert_eq!(code, 0, "shrink rejected a reproducible failure: {report}");
    assert_eq!(report["status"], json!("pass"));
    assert_eq!(report["command"], json!("shrink"));
    assert_eq!(report["source"], json!("property-test"));
    assert_eq!(report["package"], json!(DEFAULT_PACKAGE));
    assert_eq!(report["target"], json!(TARGET));
    assert_eq!(report["test"], json!(TEST));
    assert_eq!(report["seed"], json!(RECORDED_SEED));
    assert_eq!(
        report["case"],
        json!(RECORDED_CASE),
        "shrink must preserve the minimized counterexample"
    );
    assert_eq!(report["repro"], json!(format!("repros/{name}.yaml")));
    assert_eq!(report["replay"]["reproduced"], json!(true));
    assert!(
        report["replay"]["output_tail"]
            .as_str()
            .is_some_and(|tail| tail.contains(SIGNATURE)),
        "replay output lost the failure signature: {report}"
    );
    guard.claim_after_proof(&report)?;

    let text = fs::read_to_string(&guard.path)?;
    let doc: serde_yaml::Value = serde_yaml::from_str(&text)?;
    assert_eq!(
        doc.get("kind"),
        Some(&serde_yaml::Value::String("repro".to_owned())),
        "repro lost its kind: {text}"
    );
    assert_eq!(
        doc.get("source"),
        Some(&serde_yaml::Value::String("property-test".to_owned())),
        "repro lost its source: {text}"
    );
    assert_eq!(
        doc.get("package"),
        Some(&serde_yaml::Value::String(DEFAULT_PACKAGE.to_owned())),
        "repro lost its package: {text}"
    );
    assert_eq!(
        doc.get("case"),
        Some(&serde_yaml::Value::String(RECORDED_CASE.to_owned())),
        "repro lost the minimized counterexample: {text}"
    );
    assert!(
        text.contains(&format!("test: {TEST}")),
        "repro lost its test identity: {text}"
    );
    assert!(
        text.contains(&format!("seed: {RECORDED_SEED}")),
        "repro lost its seed: {text}"
    );

    let repro = shown(&guard.path)?;
    let (code, report) = run_cli(root, &["repro", "run", repro.as_str()])?;
    assert_eq!(code, 0, "repro run rejected the installed repro: {report}");
    assert_eq!(report["status"], json!("pass"));
    assert_eq!(report["command"], json!("run"));
    assert_eq!(report["package"], json!(DEFAULT_PACKAGE));
    assert_eq!(report["replay"]["reproduced"], json!(true));
    Ok(())
}

#[test]
fn shrink_captures_a_fixture_property_counterexample() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;
    let name = expected_repro_name(DEFAULT_PACKAGE, TARGET, "test", PLAIN_TEST, RECORDED_SEED);
    let mut guard = ReproGuard::at(root, &name);
    assert!(!guard.path.exists(), "isolated root must start without the repro");

    let failure = directory.path().join("plain-failure.yaml");
    write_failure_record(
        &failure,
        None,
        TARGET,
        PLAIN_TEST,
        RECORDED_SEED,
        PLAIN_SIGNATURE,
    )?;
    let failure = shown(&failure)?;

    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", failure.as_str()])?;
    assert_eq!(code, 0, "plain property shrink rejected: {report}");
    assert_eq!(report["status"], json!("pass"));
    assert_eq!(report["command"], json!("shrink"));
    assert_eq!(report["source"], json!("property-test"));
    assert_eq!(report["package"], json!(DEFAULT_PACKAGE));
    assert_eq!(report["target"], json!(TARGET));
    assert_eq!(report["test"], json!(PLAIN_TEST));
    assert_eq!(
        report["case"],
        json!(RECORDED_CASE),
        "plain property must minimize to the boundary counterexample"
    );
    guard.claim_after_proof(&report)?;

    let text = fs::read_to_string(&guard.path)?;
    assert!(
        text.contains(&format!("test: {PLAIN_TEST}")),
        "plain repro lost its test identity: {text}"
    );

    let repro = shown(&guard.path)?;
    let (code, report) = run_cli(root, &["repro", "run", repro.as_str()])?;
    assert_eq!(code, 0, "plain repro run rejected: {report}");
    assert_eq!(report["test"], json!(PLAIN_TEST));
    assert_eq!(report["replay"]["reproduced"], json!(true));
    Ok(())
}

#[test]
fn shrink_reaches_a_library_target_in_another_package() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;
    let name = expected_repro_name(VB_PACKAGE, VB_TARGET, "lib", VB_TEST, RECORDED_SEED);
    let mut guard = ReproGuard::at(root, &name);
    assert!(!guard.path.exists(), "isolated root must start without the repro");

    let failure = directory.path().join("vb-failure.yaml");
    write_failure_record(
        &failure,
        Some(VB_PACKAGE),
        VB_TARGET,
        VB_TEST,
        RECORDED_SEED,
        VB_SIGNATURE,
    )?;
    let failure = shown(&failure)?;

    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", failure.as_str()])?;
    assert_eq!(code, 0, "vb_yaml lib shrink rejected: {report}");
    assert_eq!(report["status"], json!("pass"));
    assert_eq!(report["command"], json!("shrink"));
    assert_eq!(report["source"], json!("property-test"));
    assert_eq!(report["package"], json!(VB_PACKAGE));
    assert_eq!(report["target"], json!(VB_TARGET));
    assert_eq!(report["test"], json!(VB_TEST));
    assert_eq!(report["case"], json!(RECORDED_CASE));
    guard.claim_after_proof(&report)?;

    let text = fs::read_to_string(&guard.path)?;
    assert!(
        text.contains(&format!("package: {VB_PACKAGE}")),
        "vb repro lost its package: {text}"
    );

    let repro = shown(&guard.path)?;
    let (code, report) = run_cli(root, &["repro", "run", repro.as_str()])?;
    assert_eq!(code, 0, "vb repro run rejected: {report}");
    assert_eq!(report["package"], json!(VB_PACKAGE));
    assert_eq!(report["test"], json!(VB_TEST));
    assert_eq!(report["replay"]["reproduced"], json!(true));
    Ok(())
}

#[test]
fn shrink_rejects_a_failure_without_a_proptest_marker() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;

    let failure = directory.path().join("decoy-failure.yaml");
    write_failure_record(&failure, None, TARGET, DECOY_TEST, RECORDED_SEED, SIGNATURE)?;
    let failure = shown(&failure)?;

    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", failure.as_str()])?;
    assert_eq!(code, 2, "decoy should error without a marker: {report}");
    assert_eq!(report["status"], json!("fail"));
    assert!(
        report["error"]
            .as_str()
            .is_some_and(|error| error.contains("minimal failing input")),
        "decoy error must name the missing marker: {report}"
    );
    Ok(())
}

#[test]
fn wrong_seed_or_signature_cannot_publish_a_repro() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;

    let wrong_seed = directory.path().join("wrong-seed.yaml");
    write_failure_record(
        &wrong_seed,
        None,
        TARGET,
        PASSING_TEST,
        WRONG_SEED,
        PASSING_SIGNATURE,
    )?;
    let wrong_seed = shown(&wrong_seed)?;
    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", wrong_seed.as_str()])?;
    assert_eq!(code, 1, "wrong seed should fail: {report}");
    assert_eq!(report["status"], json!("fail"));
    assert_eq!(report["stage"], json!("original-replay"));
    assert_eq!(report["replay"]["reproduced"], json!(false));
    let guard = ReproGuard::at(
        root,
        &expected_repro_name(DEFAULT_PACKAGE, TARGET, "test", PASSING_TEST, WRONG_SEED),
    );
    assert!(
        !guard.path.exists(),
        "wrong seed published a repro: {}",
        guard.path.display()
    );

    let bogus = directory.path().join("bogus-signature.yaml");
    write_failure_record(
        &bogus,
        None,
        TARGET,
        TEST,
        RECORDED_SEED,
        BOGUS_SIGNATURE,
    )?;
    let bogus = shown(&bogus)?;
    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", bogus.as_str()])?;
    assert_eq!(code, 1, "bogus signature should fail: {report}");
    assert_eq!(report["status"], json!("fail"));
    assert_eq!(report["stage"], json!("original-replay"));
    assert_eq!(report["replay"]["reproduced"], json!(false));
    assert!(
        report["replay"]["output_tail"]
            .as_str()
            .is_some_and(|tail| tail.contains(SIGNATURE)),
        "replay should still surface the recorded failure: {report}"
    );
    Ok(())
}

#[test]
fn shrink_rejects_an_incidental_signature_outside_the_diagnostic() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;

    let failure = directory.path().join("incidental-failure.yaml");
    write_failure_record(
        &failure,
        None,
        TARGET,
        INCIDENTAL_TEST,
        RECORDED_SEED,
        SIGNATURE,
    )?;
    let failure = shown(&failure)?;

    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", failure.as_str()])?;
    assert_eq!(
        code, 1,
        "incidental signature should not reproduce: {report}"
    );
    assert_eq!(report["status"], json!("fail"));
    assert_eq!(report["stage"], json!("original-replay"));
    assert_eq!(report["replay"]["reproduced"], json!(false));
    let guard = ReproGuard::at(
        root,
        &expected_repro_name(DEFAULT_PACKAGE, TARGET, "test", INCIDENTAL_TEST, RECORDED_SEED),
    );
    assert!(
        !guard.path.exists(),
        "incidental signature published a repro: {}",
        guard.path.display()
    );
    Ok(())
}

#[test]
fn repro_names_distinguish_sanitizer_collisions() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;

    let name_colon = expected_repro_name(
        DEFAULT_PACKAGE,
        TARGET,
        "test",
        "collision::double",
        RECORDED_SEED,
    );
    let name_underscore = expected_repro_name(
        DEFAULT_PACKAGE,
        TARGET,
        "test",
        "collision__double",
        RECORDED_SEED,
    );
    assert_ne!(
        name_colon, name_underscore,
        "sanitizer collisions must not share a repro name"
    );

    for (test, name) in [
        ("collision::double", name_colon.as_str()),
        ("collision__double", name_underscore.as_str()),
    ] {
        let mut guard = ReproGuard::at(root, name);
        assert!(
            !guard.path.exists(),
            "isolated root must start without the repro"
        );
        let failure = directory.path().join(format!("collision-{test}-failure.yaml"));
        write_failure_record(
            &failure,
            None,
            TARGET,
            test,
            RECORDED_SEED,
            "collision double 100",
        )?;
        let failure = shown(&failure)?;
        let (code, report) =
            run_cli(root, &["repro", "shrink", "--failure", failure.as_str()])?;
        assert_eq!(code, 0, "collision shrink {test} rejected: {report}");
        assert_eq!(report["replay"]["reproduced"], json!(true));
        guard.claim_after_proof(&report)?;
    }
    Ok(())
}

#[test]
fn malformed_property_documents_are_rejected() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;
    let cases: [(&str, &str, &str); 15] = [
        (
            "missing-seed",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\n",
            "missing field `seed`",
        ),
        (
            "missing-test",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\nseed: 1\n",
            "missing field `test`",
        ),
        (
            "package-not-member",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\npackage: no_such_package\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\n",
            "is not a workspace member",
        ),
        (
            "undeclared-target",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: no_such_target\ntest: replayed::counterexample\nseed: 1\n",
            "is not a lib or test target of package",
        ),
        (
            "run-id-set",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\nrun_id: \"7\"\n",
            "must not set run_id, db or events",
        ),
        (
            "input-set",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\ninput: \"repros/x\"\n",
            "must not set artifact or input",
        ),
        (
            "case-on-failure-record",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\ncase: \"x = 100\"\n",
            "property-test failure records must not set case",
        ),
        (
            "seed-on-fuzz",
            "kind: failure-record\nschema_version: 1\nsource: fuzz\nsignature: \"x\"\ntarget: quality_repro_property_fixture\nartifact: fuzz/artifacts/quality_repro_property_fixture/x\nseed: 5\n",
            "fuzz documents must not set seed",
        ),
        (
            "test-on-fuzz",
            "kind: failure-record\nschema_version: 1\nsource: fuzz\nsignature: \"x\"\ntarget: quality_repro_property_fixture\nartifact: fuzz/artifacts/quality_repro_property_fixture/x\ntest: replayed::counterexample\n",
            "fuzz documents must not set test",
        ),
        (
            "case-on-fuzz",
            "kind: failure-record\nschema_version: 1\nsource: fuzz\nsignature: \"x\"\ntarget: quality_repro_property_fixture\nartifact: fuzz/artifacts/quality_repro_property_fixture/x\ncase: \"x = 100\"\n",
            "fuzz documents must not set case",
        ),
        (
            "seed-on-workflow",
            "kind: failure-record\nschema_version: 1\nsource: workflow-replay\nsignature: \"x\"\nrun_id: \"42\"\nevents: [\"abcdef\"]\nseed: 5\n",
            "workflow-replay documents must not set seed",
        ),
        (
            "test-on-workflow",
            "kind: failure-record\nschema_version: 1\nsource: workflow-replay\nsignature: \"x\"\nrun_id: \"42\"\nevents: [\"abcdef\"]\ntest: replayed::counterexample\n",
            "workflow-replay documents must not set target, test, artifact or input",
        ),
        (
            "case-on-workflow",
            "kind: failure-record\nschema_version: 1\nsource: workflow-replay\nsignature: \"x\"\nrun_id: \"42\"\nevents: [\"abcdef\"]\ncase: \"x = 100\"\n",
            "workflow-replay documents must not set case",
        ),
        (
            "empty-signature",
            "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\n",
            "signature must be",
        ),
        (
            "bad-schema-version",
            "kind: failure-record\nschema_version: 2\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\n",
            "unsupported schema_version 2",
        ),
    ];
    for (name, yaml, needle) in cases {
        let path = directory.path().join(format!("{name}.yaml"));
        fs::write(&path, yaml)?;
        let shown = shown(&path)?;
        let (code, report) = run_cli(root, &["repro", "shrink", "--failure", shown.as_str()])?;
        assert_eq!(code, 2, "{name}: expected exit 2, got {report}");
        assert_eq!(report["status"], json!("fail"));
        assert!(
            report["error"]
                .as_str()
                .is_some_and(|error| error.contains(needle)),
            "{name}: expected error containing {needle:?}, got {report}"
        );
    }

    let kind = directory.path().join("kind.yaml");
    fs::write(
        &kind,
        "kind: failure-record\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\n",
    )?;
    let kind = shown(&kind)?;
    let (code, report) = run_cli(root, &["repro", "run", kind.as_str()])?;
    assert_eq!(code, 2, "wrong kind: {report}");
    assert!(
        report["error"]
            .as_str()
            .is_some_and(|error| error.contains("expected kind Repro")),
        "wrong kind: {report}"
    );

    let missing_case = directory.path().join("repro-missing-case.yaml");
    fs::write(
        &missing_case,
        "kind: repro\nschema_version: 1\nsource: property-test\nsignature: \"x\"\ntarget: quality_repro_property_fixture\ntest: replayed::counterexample\nseed: 1\n",
    )?;
    let missing_case = shown(&missing_case)?;
    let (code, report) = run_cli(root, &["repro", "run", missing_case.as_str()])?;
    assert_eq!(code, 2, "repro without case: {report}");
    assert!(
        report["error"]
            .as_str()
            .is_some_and(|error| error.contains("missing field `case`")),
        "repro without case: {report}"
    );

    let source = directory.path().join("unknown-source.yaml");
    fs::write(
        &source,
        "kind: failure-record\nschema_version: 1\nsource: crash-lab\nsignature: \"x\"\nseed: 1\n",
    )?;
    let source = shown(&source)?;
    let (code, report) = run_cli(root, &["repro", "shrink", "--failure", source.as_str()])?;
    assert_eq!(code, 2, "unknown source: {report}");
    assert!(
        report["error"]
            .as_str()
            .is_some_and(|error| error.contains("unknown variant `crash-lab`")),
        "unknown source: {report}"
    );
    Ok(())
}

#[test]
fn run_rejects_a_stale_recorded_case() -> TestResult {
    let isolated = isolated_root()?;
    let root = isolated.root.as_path();
    let directory = tempfile::tempdir_in(root)?;
    let stale = directory.path().join("stale-case.yaml");
    write_repro_document(
        &stale,
        None,
        TARGET,
        TEST,
        RECORDED_SEED,
        STALE_CASE,
        SIGNATURE,
    )?;
    let stale = shown(&stale)?;
    let (code, report) = run_cli(root, &["repro", "run", stale.as_str()])?;
    assert_eq!(code, 1, "stale case should fail: {report}");
    assert_eq!(report["status"], json!("fail"));
    assert_eq!(report["command"], json!("run"));
    assert_eq!(report["stage"], json!("case-replay"));
    assert_eq!(report["recorded_case"], json!(STALE_CASE));
    assert_eq!(report["replayed_case"], json!(RECORDED_CASE));
    assert_eq!(report["replay"]["reproduced"], json!(true));
    Ok(())
}