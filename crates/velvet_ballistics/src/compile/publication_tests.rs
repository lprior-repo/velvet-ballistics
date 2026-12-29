//! The Linux syscall replay checks each actual interruption. Here each resulting
//! filesystem state is the starting point for a new production publication.
use super::atomic_write;
use std::fs;
use std::path::Path;

type Check = Result<(), Box<dyn std::error::Error>>;

fn seed(path: &Path, state: &str) -> Check {
    match state {
        "Absent" => (),
        "Empty" => fs::write(path, b"")?,
        "Old" => fs::write(path, b"previous artifact")?,
        "New" => fs::write(path, b"compiled payload")?,
        _ => return Err(format!("unexpected publication state: {state}").into()),
    }
    Ok(())
}

fn replay(row: &str) -> Check {
    let fields: Vec<_> = row.split('|').collect();
    let [_, _, _, visible, staged] = fields.as_slice() else {
        return Err(format!("malformed CompilePublication row: {row}").into());
    };
    let dir = tempfile::tempdir()?;
    let target = dir.path().join("artifact");
    let orphan = dir.path().join(".tmp-orphan");
    seed(&target, visible)?;
    seed(&orphan, staged)?;
    let before = fs::read(&orphan).map_err(|e| e.kind());
    let entries = fs::read_dir(dir.path())?.count();
    let absent = !target.try_exists()?;
    atomic_write(&target, b"retry payload")?;
    check_assert_eq!(fs::read(&target)?, b"retry payload", "{row}");
    check_assert_eq!(fs::read(orphan).map_err(|e| e.kind()), before, "{row}");
    let count = entries
        .checked_add(usize::from(absent))
        .ok_or("entry count")?;
    check_assert_eq!(fs::read_dir(dir.path())?.count(), count, "{row}");
    Ok(())
}

#[test]
fn retry_after_every_compile_publication_cut() -> Check {
    let rows = include_str!("CompilePublication.rows");
    check_assert_eq!(rows.lines().count(), 24);
    for row in rows.lines() {
        replay(row)?;
    }
    Ok(())
}
