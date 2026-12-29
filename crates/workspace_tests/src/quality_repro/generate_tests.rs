use super::*;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

fn repo_root() -> Result<tempfile::TempDir, String> {
    let root = tempfile::tempdir().map_err(|err| err.to_string())?;
    let wt = root.path().join(WORKSPACE_TESTS_DIR);
    fs::create_dir_all(wt.join("tests")).map_err(|err| err.to_string())?;
    fs::write(
        wt.join("Cargo.toml"),
        "[package]\nname = \"workspace-tests\"\n",
    )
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
    velvet_ballistics_workspace_tests::try_assert_eq!(
        value.get("status").and_then(Value::as_str),
        Some("pass")
    )?;
    let source = root
        .path()
        .join("crates/workspace_tests/tests/proptest_foo.rs");
    velvet_ballistics_workspace_tests::ensure!(source.is_file(), "source file missing")?;
    let body = fs::read_to_string(source).map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::ensure!(
        body.contains("fn property_foo(")
            && body.contains("compile_error!(\"write property test foo before enabling it\");"),
        "missing named property or implementation guard"
    )?;
    let manifest = fs::read_to_string(root.path().join(WORKSPACE_TESTS_MANIFEST))
        .map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::ensure!(
        manifest.contains("proptest_foo"),
        "manifest missing target"
    )?;
    velvet_ballistics_workspace_tests::ensure!(
        manifest.contains("[[test]]"),
        "manifest missing test block"
    )?;
    Ok(())
}

#[test]
fn registers_fuzz_target() -> Result<(), String> {
    let root = repo_root()?;
    let value = create_at(root.path(), "fuzz-target", "bar")?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        value.get("status").and_then(Value::as_str),
        Some("pass")
    )?;
    let source = root.path().join("fuzz/fuzz_targets/bar.rs");
    velvet_ballistics_workspace_tests::ensure!(source.is_file(), "fuzz source file missing")?;
    let manifest =
        fs::read_to_string(root.path().join(FUZZ_MANIFEST)).map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::ensure!(
        manifest.contains("[[bin]]"),
        "manifest missing bin block"
    )?;
    velvet_ballistics_workspace_tests::ensure!(
        manifest.contains("bar"),
        "manifest missing target"
    )?;
    Ok(())
}

#[test]
fn rejects_duplicate_registration() -> Result<(), String> {
    let root = repo_root()?;
    create_at(root.path(), "prop-test", "foo")?;
    match create_at(root.path(), "prop-test", "foo") {
        Ok(_) => return Err("duplicate registration should fail".to_string()),
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("already registers"),
            "unexpected error: {err}"
        )?,
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn rejects_symlink_manifest() -> Result<(), String> {
    let root = repo_root()?;
    let manifest = root.path().join(WORKSPACE_TESTS_MANIFEST);
    fs::remove_file(&manifest).map_err(|err| err.to_string())?;
    let target = root.path().join("real.toml");
    fs::write(&target, "[package]\n").map_err(|err| err.to_string())?;
    symlink(&target, &manifest).map_err(|err| err.to_string())?;
    match create_at(root.path(), "prop-test", "foo") {
        Ok(_) => return Err("symlink manifest should be rejected".to_string()),
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("not a regular manifest"),
            "unexpected error: {err}"
        )?,
    }
    Ok(())
}

#[test]
#[cfg(unix)]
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
    velvet_ballistics_workspace_tests::try_assert_eq!(
        mode & 0o777,
        0o600,
        "manifest mode not preserved"
    )?;
    Ok(())
}

#[test]
fn refuses_to_clobber_existing_source() -> Result<(), String> {
    let root = repo_root()?;
    let source = root
        .path()
        .join("crates/workspace_tests/tests/proptest_foo.rs");
    fs::write(&source, "existing").map_err(|err| err.to_string())?;
    match create_at(root.path(), "prop-test", "foo") {
        Ok(_) => return Err("existing source should be refused".to_string()),
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("refusing"),
            "unexpected error: {err}"
        )?,
    }
    let manifest = fs::read_to_string(root.path().join(WORKSPACE_TESTS_MANIFEST))
        .map_err(|err| err.to_string())?;
    velvet_ballistics_workspace_tests::ensure!(
        !manifest.contains("proptest_foo"),
        "manifest was modified"
    )?;
    Ok(())
}

#[test]
fn lock_is_released_after_use() -> Result<(), String> {
    let root = repo_root()?;
    let path = lock_path(root.path());
    fs::create_dir_all(path.parent().ok_or("missing lock parent")?)
        .map_err(|err| err.to_string())?;
    {
        let _guard = acquire(&path)?;
        velvet_ballistics_workspace_tests::ensure!(acquire(&path).is_err())?;
    }
    create_at(root.path(), "prop-test", "after_unlock")?;
    velvet_ballistics_workspace_tests::ensure!(
        root.path()
            .join("crates/workspace_tests/tests/proptest_after_unlock.rs")
            .is_file()
    )?;
    Ok(())
}

#[test]
fn held_lock_blocks_registration() -> Result<(), String> {
    let root = repo_root()?;
    let path = lock_path(root.path());
    fs::create_dir_all(path.parent().ok_or("missing lock parent")?)
        .map_err(|err| err.to_string())?;
    let _guard = acquire(&path)?;
    match create_at(root.path(), "prop-test", "foo") {
        Ok(_) => return Err("registration under held lock should fail".to_string()),
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("lock busy"),
            "unexpected error: {err}"
        )?,
    }
    Ok(())
}

#[test]
fn validate_name_messages() -> Result<(), String> {
    match validate_name("") {
        Err(err) => {
            velvet_ballistics_workspace_tests::try_assert_eq!(err, "name must not be empty")?
        }
        Ok(_) => return Err("empty name should fail".to_string()),
    }
    let long = "a".repeat(65);
    match validate_name(&long) {
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("at most 64"),
            "unexpected error: {err}"
        )?,
        Ok(_) => return Err("overlong name should fail".to_string()),
    }
    match validate_name("Foo") {
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("start with a lowercase"),
            "unexpected error: {err}"
        )?,
        Ok(_) => return Err("uppercase first char should fail".to_string()),
    }
    match validate_name("foo-bar") {
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("only lowercase letters"),
            "unexpected error: {err}"
        )?,
        Ok(_) => return Err("dash should fail".to_string()),
    }
    velvet_ballistics_workspace_tests::ensure!(
        validate_name("foo_bar9").is_ok(),
        "valid name rejected"
    )?;
    Ok(())
}

#[test]
fn unknown_kind_is_rejected() -> Result<(), String> {
    let root = repo_root()?;
    match create_at(root.path(), "bogus", "foo") {
        Ok(_) => return Err("unknown kind should fail".to_string()),
        Err(err) => velvet_ballistics_workspace_tests::ensure!(
            err.contains("unknown kind"),
            "unexpected error: {err}"
        )?,
    }
    Ok(())
}

#[test]
fn refuses_directory_form_property_target() -> Result<(), String> {
    let root = repo_root()?;
    let tests = root.path().join(WORKSPACE_TESTS_DIR).join("tests");
    let target = tests.join("proptest_foo");
    fs::create_dir(&target).map_err(|err| err.to_string())?;
    fs::write(target.join("main.rs"), "// existing target").map_err(|err| err.to_string())?;
    let manifest = root.path().join(WORKSPACE_TESTS_MANIFEST);
    let before = fs::read(&manifest).map_err(|err| err.to_string())?;
    let error = create_at(root.path(), "prop-test", "foo")
        .err()
        .ok_or("accepted duplicate target")?;
    velvet_ballistics_workspace_tests::ensure!(error.contains("proptest_foo"), "{error}")?;
    velvet_ballistics_workspace_tests::ensure!(
        !tests.join("proptest_foo.rs").exists(),
        "created sibling"
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        fs::read(&manifest).map_err(|err| err.to_string())?,
        before
    )?;
    Ok(())
}
