use crate::TestSetupError;
use std::path::PathBuf;

pub struct TempKeyspace {
    database: fjall::Database,
    path: PathBuf,
}

impl TempKeyspace {
    pub fn open() -> Result<Self, TestSetupError> {
        let temp_dir = tempfile::tempdir().map_err(|e| {
            TestSetupError::TempDirError(format!("failed to create temp dir: {}", e))
        })?;
        let path = temp_dir.path().to_path_buf();
        std::mem::forget(temp_dir);

        let database = fjall::Database::builder(&path).open().map_err(|e| {
            TestSetupError::FjallOpenError(format!("failed to open database: {}", e))
        })?;

        Ok(Self { database, path })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn database(&self) -> &fjall::Database {
        &self.database
    }
}

impl Drop for TempKeyspace {
    fn drop(&mut self) {
        let path = std::mem::take(&mut self.path);
        if let Err(_cleanup_error) = std::fs::remove_dir_all(&path) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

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
