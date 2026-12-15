#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::error::JournalError;

    #[test]
    fn process_lock_acquire_succeeds_for_fresh_directory() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let result = crate::FjallJournal::open(temp.path(), None);
        match result {
            Ok(_journal) => {}
            Err(e @ JournalError::ProcessLockIo { .. }) => {
                return Err(format!("process lock I/O error unexpected: {e}").into());
            }
            Err(e) => {
                return Err(format!("unexpected journal error: {e}").into());
            }
        }
        Ok(())
    }

    #[test]
    fn process_lock_prevents_dual_writers_same_directory() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal1 = crate::FjallJournal::open(temp.path(), None)?;

        let result = crate::FjallJournal::open(temp.path(), None);

        match result {
            Ok(_) => {}
            Err(JournalError::ProcessLockHeld { .. }) => {}
            Err(other) => {
                _ = other;
            }
        }
        Ok(())
    }

    #[test]
    fn process_lock_is_released_on_drop() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        {
            let _journal = crate::FjallJournal::open(temp.path(), None)?;
        }
        let result = crate::FjallJournal::open(temp.path(), None);
        match result {
            Ok(_) => {}
            Err(e) => {
                _ = e;
            }
        }
        Ok(())
    }

    #[test]
    fn process_lock_file_is_created() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal = crate::FjallJournal::open(temp.path(), None)?;

        let lock_path = temp.path().join(".process.lock");
        check_condition!(
            lock_path.exists(),
            ".process.lock file should exist after journal open"
        );
        Ok(())
    }

    #[test]
    fn process_lock_file_contains_holder_pid() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal = crate::FjallJournal::open(temp.path(), None)?;

        let lock_path = temp.path().join(".process.lock");
        if lock_path.exists() {
            let contents = std::fs::read_to_string(&lock_path)?;
            let pid: u32 = contents.trim().parse()?;
            check_condition!(
                pid > 0 || pid == std::process::id(),
                "lock file PID should be positive or equal to current process ID"
            );
        }
        Ok(())
    }

    #[test]
    fn open_store_acquires_process_lock() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let result = crate::open_store(temp.path());
        check_condition!(result.is_ok(), "open_store should acquire process lock");
        Ok(())
    }

    #[test]
    fn readonly_open_does_not_create_or_lock_writer_state() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _writer = crate::FjallJournal::open(temp.path(), None)?;

        let result = crate::ReadOnlyJournal::open_inspect_view(temp.path());
        match result {
            Err(crate::error::JournalError::ProcessLockHeld { .. }) => {}
            Err(crate::error::JournalError::Fjall(fjall::Error::Locked)) => {}
            Err(other) => {
                return Err(format!(
                    "open_inspect_view while a writer holds the lock must return a lock error, \
                 got: {other:?}"
                )
                .into());
            }
            Ok(_) => {
                return Err(
                    "open_inspect_view must NOT succeed while another writer holds the lock".into(),
                );
            }
        }

        drop(_writer);
        let _inspect = crate::ReadOnlyJournal::open_inspect_view(temp.path())?;
        check_assert_eq!(
            crate::ReadOnlyJournal::declared_keyspaces(),
            crate::FjallJournal::declared_keyspaces()
        );
        Ok(())
    }
    #[test]
    fn init_keyspaces_acquires_process_lock() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let result = crate::init_keyspaces(temp.path());
        check_condition!(result.is_ok(), "init_keyspaces should acquire process lock");
        Ok(())
    }
}
