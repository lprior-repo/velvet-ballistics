use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn doctor_probe_leaves_no_run_visible_to_startup_discovery() -> TestResult {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    let _exit = cmd_doctor(Some(db.as_path()), OutputFormat::Yaml);

    let journal = vb_storage::FjallJournal::open(db.as_path(), None)?;
    let mut visited = Vec::new();
    journal.try_for_each_startup_run_bounded(
        std::num::NonZeroUsize::new(1024).ok_or("row limit")?,
        std::num::NonZeroUsize::new(1 << 20).ok_or("byte limit")?,
        |found| {
            visited.push(found.run);
            Ok::<(), vb_storage::JournalError>(())
        },
    )?;
    if !visited.is_empty() {
        return Err(format!("doctor left run rows behind: {visited:?}").into());
    }
    Ok(())
}
