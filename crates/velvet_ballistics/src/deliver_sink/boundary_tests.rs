#![cfg(test)]

use std::fs;
use std::path::Path;

use serde_json::json;

use super::{
    DeliverSinkError, DeliverTarget, parse_deliver_target, persist_temp_file, temporary_path,
    validate_new_file_path, write_json_line,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn directory() -> TestResult<tempfile::TempDir> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/deliver-sink-boundary-tests");
    fs::create_dir_all(&root)?;
    Ok(tempfile::Builder::new()
        .prefix("vb-deliver-")
        .tempdir_in(root)?)
}

fn target(path: &Path) -> TestResult<DeliverTarget> {
    Ok(
        parse_deliver_target(&format!("file:{}", path.to_str().ok_or("UTF-8 path")?))
            .map_err(|error| error.to_string())?,
    )
}

fn assert_blocked_without_writing(path: &Path) -> TestResult {
    assert!(!path.try_exists()?);
    assert_eq!(
        parse_deliver_target(&format!("file:{}", path.to_str().ok_or("UTF-8 path")?)),
        Err(DeliverSinkError::BlockedPath)
    );
    assert_eq!(
        validate_new_file_path(path),
        Err(DeliverSinkError::BlockedPath)
    );
    assert!(!path.try_exists()?);
    Ok(())
}

#[test]
fn deliver_boundary_exact_max_path_bytes_reaches_root_validation() {
    let prefix = "/dev/";
    let mut path = format!(
        "{prefix}{}",
        "a".repeat(super::MAX_PATH_BYTES.saturating_sub(prefix.len()))
    );
    assert_eq!(path.len(), 4096);
    assert_eq!(
        validate_new_file_path(Path::new(&path)),
        Err(DeliverSinkError::BlockedPath)
    );
    path.push('a');
    assert_eq!(
        validate_new_file_path(Path::new(&path)),
        Err(DeliverSinkError::OverlongPath)
    );
}

#[test]
fn deliver_boundary_non_directory_parent_returns_io_error() -> TestResult {
    let dir = directory()?;
    let blocker = dir.path().join("file");
    fs::write(&blocker, b"x")?;
    assert_eq!(
        validate_new_file_path(&blocker.join("out.jsonl")),
        Err(DeliverSinkError::Io(std::io::ErrorKind::NotADirectory))
    );
    assert_eq!(fs::read(blocker)?, b"x");
    Ok(())
}

#[test]
fn deliver_boundary_dot_parent_aliases_are_blocked_parse_only() -> TestResult {
    let dir = directory()?;
    let unique = dir
        .path()
        .file_name()
        .ok_or("fixture name")?
        .to_string_lossy();
    let depth = dir
        .path()
        .components()
        .filter(|component| matches!(component, std::path::Component::Normal(_)))
        .count();
    let up = "../".repeat(depth);
    for root in ["dev/shm", "proc", "sys"] {
        let path = format!(
            "{}/{up}{root}/{unique}-never-created.jsonl",
            dir.path().display()
        );
        assert_blocked_without_writing(Path::new(&path))?;
    }
    Ok(())
}

#[test]
fn deliver_boundary_symlink_parent_aliases_are_blocked_parse_only() -> TestResult {
    let dir = directory()?;
    for (index, root) in ["/dev/shm", "/proc", "/sys"].iter().enumerate() {
        let alias = dir.path().join(format!("alias-{index}"));
        std::os::unix::fs::symlink(root, &alias)?;
        let unique = dir.path().file_name().ok_or("fixture name")?;
        assert_blocked_without_writing(&alias.join(unique))?;
    }
    Ok(())
}

fn publish_name(name: &str) -> TestResult {
    let dir = directory()?;
    let path = dir.path().join(name);
    assert_eq!(target(&path)?, DeliverTarget::NewFile(path.clone()));
    let value = json!({"delivery": [1, true, "exact"]});
    assert_eq!(write_json_line(&target(&path)?, &value), Ok(()));
    assert_eq!(fs::read(&path)?, b"{\"delivery\":[1,true,\"exact\"]}\n");
    let stage = temporary_path(&path).map_err(|error| error.to_string())?;
    assert!(stage.file_name().ok_or("stage")?.as_encoded_bytes().len() <= 255);
    assert!(!stage.try_exists()?);
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    assert_eq!(
        write_json_line(&DeliverTarget::NewFile(path.clone()), &value),
        Err(DeliverSinkError::ExistingFile)
    );
    assert_eq!(fs::read(&path)?, b"{\"delivery\":[1,true,\"exact\"]}\n");
    Ok(())
}

#[test]
fn deliver_boundary_250_byte_name_keeps_common_stage_spelling() -> TestResult {
    let dir = directory()?;
    let name = "a".repeat(250);
    let path = dir.path().join(&name);
    assert_eq!(
        temporary_path(&path).map_err(|error| error.to_string())?,
        dir.path().join(format!(".{name}.tmp"))
    );
    publish_name(&name)
}

#[test]
fn deliver_boundary_251_byte_name_publishes_exact_line() -> TestResult {
    publish_name(&"b".repeat(251))
}

#[test]
fn deliver_boundary_255_byte_name_publishes_exact_line() -> TestResult {
    publish_name(&"c".repeat(255))
}

#[test]
fn deliver_boundary_unicode_255_bytes_publishes_exact_line() -> TestResult {
    let name = format!("{}x", "é".repeat(127));
    assert_eq!(name.len(), 255);
    publish_name(&name)
}

#[test]
fn deliver_boundary_long_names_preserve_foreign_stage_ownership() -> TestResult {
    let dir = directory()?;
    let path = dir.path().join("d".repeat(255));
    let stage = temporary_path(&path).map_err(|error| error.to_string())?;
    fs::write(&stage, b"foreign stage")?;
    assert_eq!(
        write_json_line(&target(&path)?, &json!(1)),
        Err(DeliverSinkError::ExistingFile)
    );
    assert!(!path.try_exists()?);
    assert_eq!(fs::read(&stage)?, b"foreign stage");
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    Ok(())
}

#[test]
fn deliver_boundary_long_owned_stage_is_cleaned_on_publication_conflict() -> TestResult {
    let dir = directory()?;
    let path = dir.path().join("e".repeat(255));
    let stage = temporary_path(&path).map_err(|error| error.to_string())?;
    fs::write(&stage, b"owned stage")?;
    fs::write(&path, b"existing target")?;
    assert_eq!(
        persist_temp_file(&stage, &path),
        Err(DeliverSinkError::ExistingFile)
    );
    assert!(!stage.try_exists()?);
    assert_eq!(fs::read(&path)?, b"existing target");
    Ok(())
}

#[test]
fn deliver_boundary_allowed_parent_alias_keeps_input_path_and_writes() -> TestResult {
    let dir = directory()?;
    let actual = dir.path().join("actual");
    fs::create_dir(&actual)?;
    let alias = dir.path().join("alias");
    std::os::unix::fs::symlink(&actual, &alias)?;
    let path = alias.join("out.jsonl");
    assert_eq!(target(&path)?, DeliverTarget::NewFile(path.clone()));
    assert_eq!(write_json_line(&target(&path)?, &json!("valid")), Ok(()));
    assert_eq!(fs::read(actual.join("out.jsonl"))?, b"\"valid\"\n");
    assert!(!actual.join(".out.jsonl.tmp").try_exists()?);
    Ok(())
}

#[test]
fn deliver_boundary_dangling_symlink_target_is_rejected_parse_only() -> TestResult {
    let dir = directory()?;
    let missing_target = dir.path().join("does-not-exist.jsonl");
    let link = dir.path().join("dangling.jsonl");
    std::os::unix::fs::symlink(&missing_target, &link)?;
    assert_eq!(
        parse_deliver_target(&format!("file:{}", link.to_str().ok_or("UTF-8 path")?)),
        Err(DeliverSinkError::ExistingFile)
    );
    assert_eq!(
        validate_new_file_path(&link),
        Err(DeliverSinkError::ExistingFile)
    );
    assert!(!missing_target.try_exists()?);
    Ok(())
}
