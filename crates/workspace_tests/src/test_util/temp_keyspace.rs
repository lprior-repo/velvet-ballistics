use crate::TestSetupError;

/// An isolated Fjall database that cleans up its temporary directory on drop.
pub struct TempKeyspace {
    // Fields drop in declaration order: release Fjall's locks before cleanup.
    database: fjall::Database,
    temp_dir: tempfile::TempDir,
}

impl TempKeyspace {
    /// Open a new isolated Fjall database in a temporary directory.
    ///
    /// # Errors
    ///
    /// Returns `TestSetupError::TempDirError` or `TestSetupError::FjallOpenError`
    /// on failure.
    pub fn open() -> Result<Self, TestSetupError> {
        let temp_dir = tempfile::tempdir().map_err(|e| {
            TestSetupError::TempDirError(format!("failed to create temp dir: {}", e))
        })?;
        let database = fjall::Database::builder(temp_dir.path())
            .open()
            .map_err(|e| {
                TestSetupError::FjallOpenError(format!("failed to open database: {}", e))
            })?;

        Ok(Self { database, temp_dir })
    }

    /// Return the filesystem path of the temporary database.
    pub fn path(&self) -> &std::path::Path {
        self.temp_dir.path()
    }

    /// Access the underlying `fjall::Database`.
    pub fn database(&self) -> &fjall::Database {
        &self.database
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::PathBuf;

    #[test]
    fn temp_keyspace_cleanup() -> Result<(), TestSetupError> {
        let temp = TempKeyspace::open()?;
        let path = temp.path().to_path_buf();
        drop(temp);
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn temp_keyspace_uniqueness() -> Result<(), TestSetupError> {
        let mut paths = HashSet::new();
        for _ in 0..100 {
            let temp = TempKeyspace::open()?;
            let path = temp.path().to_path_buf();
            assert!(paths.insert(path));
        }
        Ok(())
    }

    #[test]
    fn temp_keyspace_concurrent_uniqueness() -> Result<(), String> {
        use std::thread;

        let handles: Vec<_> = (0..10)
            .map(|_| {
                thread::spawn(|| -> Result<HashSet<PathBuf>, TestSetupError> {
                    let mut paths = HashSet::new();
                    for _ in 0..10 {
                        let temp = TempKeyspace::open()?;
                        let path = temp.path().to_path_buf();
                        assert!(paths.insert(path));
                    }
                    Ok(paths)
                })
            })
            .collect();

        let mut all_paths = HashSet::new();
        for h in handles {
            let paths = h
                .join()
                .map_err(|_| "worker thread panicked".to_string())?
                .map_err(|e| e.to_string())?;
            for p in paths {
                assert!(all_paths.insert(p));
            }
        }
        Ok(())
    }
}
