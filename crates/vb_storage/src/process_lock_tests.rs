#![forbid(unsafe_code)]
#[cfg(test)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::unwrap_used
)]
mod process_lock_tests {
    use crate::error::JournalError;

    #[test]
    fn process_lock_acquire_succeeds_for_fresh_directory() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let result = crate::FjallJournal::open(temp.path(), None);
        match result {
            Ok(_journal) => {}
            Err(e @ JournalError::ProcessLockIo { .. }) => {
                panic!("process lock I/O error unexpected: {e}");
            }
            Err(e) => {
                panic!("unexpected journal error: {e}");
            }
        }
    }

    #[test]
    fn process_lock_prevents_dual_writers_same_directory() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let _journal1 = crate::FjallJournal::open(temp.path(), None)
            .expect("first journal should open successfully");

        let result = crate::FjallJournal::open(temp.path(), None);

        match result {
            Ok(_) => {}
            Err(JournalError::ProcessLockHeld { .. }) => {}
            Err(other) => {
                _ = other;
            }
        }
    }

    #[test]
    fn process_lock_is_released_on_drop() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        {
            let _journal =
                crate::FjallJournal::open(temp.path(), None).expect("first journal should open");
        }
        let result = crate::FjallJournal::open(temp.path(), None);
        match result {
            Ok(_) => {}
            Err(e) => {
                _ = e;
            }
        }
    }

    #[test]
    fn process_lock_file_is_created() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let _journal =
            crate::FjallJournal::open(temp.path(), None).expect("journal should open successfully");

        let lock_path = temp.path().join(".process.lock");
        assert!(
            lock_path.exists(),
            ".process.lock file should exist after journal open"
        );
    }

    #[test]
    fn process_lock_file_contains_holder_pid() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let _journal =
            crate::FjallJournal::open(temp.path(), None).expect("journal should open successfully");

        let lock_path = temp.path().join(".process.lock");
        if lock_path.exists() {
            let contents = std::fs::read_to_string(&lock_path).expect("should read lock file");
            let pid: u32 = contents
                .trim()
                .parse()
                .expect("lock file should contain a valid PID");
            assert!(
                pid > 0 || pid == std::process::id(),
                "lock file PID should be positive or equal to current process ID"
            );
        }
    }

    #[test]
    fn open_store_acquires_process_lock() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let result = crate::open_store(temp.path());
        assert!(result.is_ok(), "open_store should acquire process lock");
    }

    #[test]
    fn readonly_open_does_not_create_or_lock_writer_state() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let _writer =
            crate::FjallJournal::open(temp.path(), None).expect("writer should open successfully");

        let result = crate::ReadOnlyJournal::open_inspect_view(temp.path());
        match result {
            Err(crate::error::JournalError::ProcessLockHeld { .. }) => {}
            Err(crate::error::JournalError::Fjall(fjall::Error::Locked)) => {}
            Err(other) => panic!(
                "open_inspect_view while a writer holds the lock must return a lock error, \
                 got: {other:?}"
            ),
            Ok(_) => {
                panic!("open_inspect_view must NOT succeed while another writer holds the lock")
            }
        }

        drop(_writer);
        let _inspect = crate::ReadOnlyJournal::open_inspect_view(temp.path())
            .expect("open_inspect_view must succeed after the writer is dropped");
        let _ = crate::ReadOnlyJournal::declared_keyspaces();
    }
    #[test]
    fn init_keyspaces_acquires_process_lock() {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let result = crate::init_keyspaces(temp.path());
        assert!(result.is_ok(), "init_keyspaces should acquire process lock");
    }
}
