use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

const WORKSPACE_TESTS_DIR: &str = "crates/workspace_tests";
const WORKSPACE_TESTS_MANIFEST: &str = "crates/workspace_tests/Cargo.toml";
const FUZZ_TARGET_DIR: &str = "fuzz/fuzz_targets";
const FUZZ_MANIFEST: &str = "fuzz/Cargo.toml";
const MAX_NAME_LEN: usize = 64;
const NAME_PLACEHOLDER: &str = "@NAME@";
const LOCK_DIR: &str = "target/quality-repro";
const LOCK_FILE: &str = "generate.lock";
const LOCK_ATTEMPTS: u32 = 10;
const LOCK_PAUSE: Duration = Duration::from_millis(10);

const PROPTEST_TEMPLATE: &str = r#"#![forbid(unsafe_code)]

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::Taint;
use vb_storage::slot_extra::{
    DecodedSlotWrittenExtra, SlotWrittenExtraError, decode_slot_written_extra,
    encode_slot_written_extra,
};

fn taint_strategy() -> impl Strategy<Value = Taint> {
    prop_oneof![
        Just(Taint::Clean),
        Just(Taint::DerivedFromSecret),
        Just(Taint::Secret),
        Just(Taint::Random),
        Just(Taint::TimeDependent),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn slot_written_extra_round_trips(
        taint in taint_strategy(),
        frame_extra in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..256)),
    ) {
        let encoded = encode_slot_written_extra(taint, frame_extra.clone())
            .map_err(|err| TestCaseError::fail(format!("encode failed: {err:?}")))?;
        match decode_slot_written_extra(&encoded) {
            Ok(DecodedSlotWrittenExtra::Envelope(envelope)) => {
                prop_assert_eq!(envelope.taint, taint);
                prop_assert_eq!(envelope.frame_extra, frame_extra);
            }
            other => {
                return Err(TestCaseError::fail(format!(
                    "encoded envelope decoded as {other:?}"
                )));
            }
        }
    }

    #[test]
    fn arbitrary_bytes_decode_to_value_or_decode_failed(
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
    ) {
        if let Err(err) = decode_slot_written_extra(&bytes) {
            prop_assert_eq!(err, SlotWrittenExtraError::DecodeFailed);
        }
    }
}
"#;

const FUZZ_TEMPLATE: &str = r#"#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_ipc::{IPC_HEADER_LEN, decode_frame_header};

fuzz_target!(|data: &[u8]| {
    let Some(bytes) = data.first_chunk::<IPC_HEADER_LEN>() else {
        return;
    };
    let Ok(header) = decode_frame_header(bytes) else {
        return;
    };
    let reencoded = header.encode().ok();
    assert_eq!(
        reencoded.as_ref().map(|encoded| encoded.as_slice()),
        Some(bytes.as_slice()),
        "decoded IPC header must re-encode to its input bytes"
    );
});
"#;

struct Plan {
    kind: &'static str,
    source_path: String,
    source: String,
    manifest_path: &'static str,
    manifest_block: String,
    manifest_claims: [String; 2],
}

struct Lock {
    path: PathBuf,
    _file: fs::File,
}

impl Lock {
    fn acquire(path: &Path) -> Result<Lock, String> {
        let mut attempts = 0u32;
        loop {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(file) => return Ok(Lock { path: path.to_path_buf(), _file: file }),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    if attempts >= LOCK_ATTEMPTS {
                        return Err(format!("generator lock busy: {}", path.display()));
                    }
                    thread::sleep(LOCK_PAUSE);
                    attempts = attempts.saturating_add(1);
                }
                Err(err) => return Err(format!("lock {}: {err}", path.display())),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Err(_cleanup_error) = fs::remove_file(&self.path) {}
    }
}

pub(super) fn create(kind: &str, name: &str) -> Result<Value, String> {
    create_at(Path::new("."), kind, name)
}

fn create_at(root: &Path, kind: &str, name: &str) -> Result<Value, String> {
    validate_name(name)?;
    let plan = match kind {
        "prop-test" => plan_prop_test(name),
        "fuzz-target" => plan_fuzz_target(name),
        other => {
            return Err(format!(
                "unknown kind `{other}`; expected `prop-test` or `fuzz-target`"
            ));
        }
    };
    apply(root, &plan)
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("name must not be empty".to_string());
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(format!("name must be at most {MAX_NAME_LEN} characters"));
    }
    let mut chars = name.chars();
    let first = chars.next();
    if !first.is_some_and(|c| c.is_ascii_lowercase()) {
        return Err("name must start with a lowercase letter".to_string());
    }
    if !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(
            "name may contain only lowercase letters, digits, and underscores after the first character"
                .to_string(),
        );
    }
    Ok(())
}

fn plan_prop_test(name: &str) -> Plan {
    let stem = format!("proptest_{name}");
    let manifest_path = format!("tests/{stem}.rs");
    Plan {
        kind: "prop-test",
        source_path: format!("{WORKSPACE_TESTS_DIR}/{manifest_path}"),
        source: PROPTEST_TEMPLATE.replace(NAME_PLACEHOLDER, name),
        manifest_path: WORKSPACE_TESTS_MANIFEST,
        manifest_block: format!("\n[[test]]\nname = \"{stem}\"\npath = \"{manifest_path}\"\n"),
        manifest_claims: [
            format!("name = \"{stem}\""),
            format!("path = \"{manifest_path}\""),
        ],
    }
}

fn plan_fuzz_target(name: &str) -> Plan {
    let manifest_path = format!("fuzz_targets/{name}.rs");
    Plan {
        kind: "fuzz-target",
        source_path: format!("{FUZZ_TARGET_DIR}/{name}.rs"),
        source: FUZZ_TEMPLATE.replace(NAME_PLACEHOLDER, name),
        manifest_path: FUZZ_MANIFEST,
        manifest_block: format!(
            "\n[[bin]]\nname = \"{name}\"\npath = \"{manifest_path}\"\n\
             test = false\ndoc = false\nbench = false\n"
        ),
        manifest_claims: [
            format!("name = \"{name}\""),
            format!("path = \"{manifest_path}\""),
        ],
    }
}

fn apply(root: &Path, plan: &Plan) -> Result<Value, String> {
    let lock_dir = root.join(LOCK_DIR);
    fs::create_dir_all(&lock_dir).map_err(|err| err.to_string())?;
    let _lock = Lock::acquire(&lock_dir.join(LOCK_FILE))?;
    let manifest_path = root.join(plan.manifest_path);
    let metadata = fs::symlink_metadata(&manifest_path).map_err(|err| err.to_string())?;
    if !metadata.is_file() {
        return Err(format!("not a regular manifest: {}", manifest_path.display()));
    }
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|err| format!("read {}: {err}", manifest_path.display()))?;
    let already_registered = manifest.lines().map(str::trim).any(|line| {
        plan.manifest_claims
            .iter()
            .any(|claim| claim.as_str() == line)
    });
    if already_registered {
        return Err(format!(
            "{} already registers this target",
            manifest_path.display()
        ));
    }
    let updated = append_block(manifest, &plan.manifest_block);
    let source_path = root.join(&plan.source_path);
    write_new(&source_path, &plan.source)?;
    replace_file(&manifest_path, &updated).map_err(|err| rollback(err, &source_path))?;
    Ok(json!({
        "status": "pass",
        "kind": plan.kind,
        "paths": [plan.source_path, plan.manifest_path],
    }))
}

fn append_block(mut manifest: String, block: &str) -> String {
    if !manifest.ends_with('\n') {
        manifest.push('\n');
    }
    manifest.push_str(block);
    manifest
}

fn write_new(path: &Path, contents: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| {
            format!("refusing to overwrite or create {}: {err}", path.display())
        })?;
    file.write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|err| rollback(format!("write {}: {err}", path.display()), path))
}

fn replace_file(path: &Path, contents: &str) -> Result<(), String> {
    let staged = staged_path(path);
    let permissions = fs::metadata(path).map_err(|err| err.to_string())?.permissions();
    write_new(&staged, contents)?;
    fs::set_permissions(&staged, permissions)
        .and_then(|()| fs::rename(&staged, path))
        .map_err(|err| rollback(format!("replace {}: {err}", path.display()), &staged))
}

fn staged_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.vb-generate.tmp", path.display()))
}

fn rollback(message: String, path: &Path) -> String {
    match fs::remove_file(path) {
        Ok(()) => message,
        Err(err) => format!("{message}; also failed to remove {}: {err}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn repo_root() -> Result<tempfile::TempDir, String> {
        let root = tempfile::tempdir().map_err(|err| err.to_string())?;
        let wt = root.path().join(WORKSPACE_TESTS_DIR);
        fs::create_dir_all(wt.join("tests")).map_err(|err| err.to_string())?;
        fs::write(wt.join("Cargo.toml"), "[package]\nname = \"workspace-tests\"\n")
            .map_err(|err| err.to_string())?;
        let fz = root.path().join("fuzz");
        fs::create_dir_all(fz.join("fuzz_targets")).map_err(|err| err.to_string())?;
        fs::write(fz.join("Cargo.toml"), "[package]\nname = \"fuzz\"\n")
            .map_err(|err| err.to_string())?;
        Ok(root)
    }

    fn lock_path(root: &Path) -> PathBuf {
        root.join(LOCK_DIR).join(LOCK_FILE)
    }

    #[test]
    fn registers_prop_test() -> Result<(), String> {
        let root = repo_root()?;
        let value = create_at(root.path(), "prop-test", "foo")?;
        assert_eq!(value.get("status").and_then(Value::as_str), Some("pass"));
        let source = root.path().join("crates/workspace_tests/tests/proptest_foo.rs");
        assert!(source.is_file(), "source file missing");
        let manifest = fs::read_to_string(root.path().join(WORKSPACE_TESTS_MANIFEST))
            .map_err(|err| err.to_string())?;
        assert!(manifest.contains("proptest_foo"), "manifest missing target");
        assert!(manifest.contains("[[test]]"), "manifest missing test block");
        Ok(())
    }

    #[test]
    fn registers_fuzz_target() -> Result<(), String> {
        let root = repo_root()?;
        let value = create_at(root.path(), "fuzz-target", "bar")?;
        assert_eq!(value.get("status").and_then(Value::as_str), Some("pass"));
        let source = root.path().join("fuzz/fuzz_targets/bar.rs");
        assert!(source.is_file(), "fuzz source file missing");
        let manifest = fs::read_to_string(root.path().join(FUZZ_MANIFEST))
            .map_err(|err| err.to_string())?;
        assert!(manifest.contains("[[bin]]"), "manifest missing bin block");
        assert!(manifest.contains("bar"), "manifest missing target");
        Ok(())
    }

    #[test]
    fn rejects_duplicate_registration() -> Result<(), String> {
        let root = repo_root()?;
        create_at(root.path(), "prop-test", "foo")?;
        match create_at(root.path(), "prop-test", "foo") {
            Ok(_) => return Err("duplicate registration should fail".to_string()),
            Err(err) => assert!(err.contains("already registers"), "unexpected error: {err}"),
        }
        Ok(())
    }

    #[test]
    fn rejects_symlink_manifest() -> Result<(), String> {
        let root = repo_root()?;
        let manifest = root.path().join(WORKSPACE_TESTS_MANIFEST);
        fs::remove_file(&manifest).map_err(|err| err.to_string())?;
        let target = root.path().join("real.toml");
        fs::write(&target, "[package]\n").map_err(|err| err.to_string())?;
        symlink(&target, &manifest).map_err(|err| err.to_string())?;
        match create_at(root.path(), "prop-test", "foo") {
            Ok(_) => return Err("symlink manifest should be rejected".to_string()),
            Err(err) => {
                assert!(err.contains("not a regular manifest"), "unexpected error: {err}")
            }
        }
        Ok(())
    }

    #[test]
    fn preserves_manifest_mode() -> Result<(), String> {
        let root = repo_root()?;
        let manifest = root.path().join(WORKSPACE_TESTS_MANIFEST);
        fs::set_permissions(&manifest, fs::Permissions::from_mode(0o600))
            .map_err(|err| err.to_string())?;
        create_at(root.path(), "prop-test", "foo")?;
        let mode = fs::metadata(&manifest)
            .map_err(|err| err.to_string())?
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "manifest mode not preserved");
        Ok(())
    }

    #[test]
    fn refuses_to_clobber_existing_source() -> Result<(), String> {
        let root = repo_root()?;
        let source = root.path().join("crates/workspace_tests/tests/proptest_foo.rs");
        fs::write(&source, "existing").map_err(|err| err.to_string())?;
        match create_at(root.path(), "prop-test", "foo") {
            Ok(_) => return Err("existing source should be refused".to_string()),
            Err(err) => assert!(err.contains("refusing"), "unexpected error: {err}"),
        }
        let manifest = fs::read_to_string(root.path().join(WORKSPACE_TESTS_MANIFEST))
            .map_err(|err| err.to_string())?;
        assert!(!manifest.contains("proptest_foo"), "manifest was modified");
        Ok(())
    }

    #[test]
    fn lock_is_released_after_use() -> Result<(), String> {
        let root = repo_root()?;
        let path = lock_path(root.path());
        fs::create_dir_all(path.parent().ok_or("missing lock parent")?)
            .map_err(|err| err.to_string())?;
        {
            let _guard = Lock::acquire(&path)?;
            assert!(path.exists(), "lock file not created");
        }
        assert!(!path.exists(), "lock file not released");
        Ok(())
    }

    #[test]
    fn held_lock_blocks_registration() -> Result<(), String> {
        let root = repo_root()?;
        let path = lock_path(root.path());
        fs::create_dir_all(path.parent().ok_or("missing lock parent")?)
            .map_err(|err| err.to_string())?;
        let _guard = Lock::acquire(&path)?;
        match create_at(root.path(), "prop-test", "foo") {
            Ok(_) => return Err("registration under held lock should fail".to_string()),
            Err(err) => assert!(err.contains("lock busy"), "unexpected error: {err}"),
        }
        Ok(())
    }

    #[test]
    fn validate_name_messages() -> Result<(), String> {
        match validate_name("") {
            Err(err) => assert_eq!(err, "name must not be empty"),
            Ok(_) => return Err("empty name should fail".to_string()),
        }
        let long = "a".repeat(65);
        match validate_name(&long) {
            Err(err) => assert!(err.contains("at most 64"), "unexpected error: {err}"),
            Ok(_) => return Err("overlong name should fail".to_string()),
        }
        match validate_name("Foo") {
            Err(err) => assert!(err.contains("start with a lowercase"), "unexpected error: {err}"),
            Ok(_) => return Err("uppercase first char should fail".to_string()),
        }
        match validate_name("foo-bar") {
            Err(err) => assert!(err.contains("only lowercase letters"), "unexpected error: {err}"),
            Ok(_) => return Err("dash should fail".to_string()),
        }
        assert!(validate_name("foo_bar9").is_ok(), "valid name rejected");
        Ok(())
    }

    #[test]
    fn unknown_kind_is_rejected() -> Result<(), String> {
        let root = repo_root()?;
        match create_at(root.path(), "bogus", "foo") {
            Ok(_) => return Err("unknown kind should fail".to_string()),
            Err(err) => assert!(err.contains("unknown kind"), "unexpected error: {err}"),
        }
        Ok(())
    }
}