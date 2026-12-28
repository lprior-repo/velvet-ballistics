//! A power loss for tests: a copy of a Fjall database without the end of its journal file.
use std::io::Read;
use std::path::Path;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

const FILE: &str = "0.jnl";
const HEAD: u64 = 64 * 1024;

/// A database that no other path uses, and where its journal file ends behind each batch.
pub(super) struct Own {
    dir: tempfile::TempDir,
    ends: Vec<usize>,
}

impl Own {
    pub(super) fn new(dir: tempfile::TempDir, journal: &crate::FjallJournal) -> Check<Self> {
        journal.database.persist(fjall::PersistMode::Buffer)?;
        let ends = vec![written(dir.path())?.len()];
        Ok(Self { dir, ends })
    }

    pub(super) fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Remembers the end of the file if a batch was written.
    pub(super) fn note(&mut self, journal: &crate::FjallJournal) -> Check {
        journal.database.persist(fjall::PersistMode::Buffer)?;
        let end = written(self.path())?.len();
        if self.ends.last().is_some_and(|last| *last < end) {
            self.ends.push(end);
        }
        Ok(())
    }

    /// Cuts a copy in the middle of the first batch that is lost.
    pub(super) fn lose(&self, batches: usize) -> Check<Self> {
        let (kept, lost) = self.ends.split_at(self.ends.len() - batches);
        let end = *kept.last().ok_or("no start")?;
        let dir = tempfile::tempdir()?;
        copy(self.path(), dir.path())?;
        let mut file = written(self.path())?;
        file.truncate(lost.first().map_or(end, |next| end + (next - end) / 2));
        std::fs::write(dir.path().join(FILE), file)?;
        let ends = kept.to_vec();
        Ok(Self { dir, ends })
    }
}

/// Fjall fills many megabytes with zeros in advance. The last batch ends in a letter.
fn written(dir: &Path) -> Check<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(dir.join(FILE))?
        .take(HEAD)
        .read_to_end(&mut bytes)?;
    let last = bytes.iter().rposition(|byte| *byte != 0);
    bytes.truncate(last.map_or(0, |at| at + 1));
    assert!(u64::try_from(bytes.len())? < HEAD, "the file is too long");
    Ok(bytes)
}

/// Everything but the journal file.
fn copy(from: &Path, to: &Path) -> Check {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir(&target)?;
            copy(&entry.path(), &target)?;
        } else if entry.file_name() != FILE {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
