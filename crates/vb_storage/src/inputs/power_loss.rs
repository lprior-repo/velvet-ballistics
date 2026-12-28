//! A power loss for tests: a copy of a Fjall database without the end of its journal file.
use crate::FjallJournal;
use std::io::Read;
use std::path::Path;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

const FILE: &str = "0.jnl";

/// Where the journal file ends behind each batch that was written since the start.
pub(super) struct Ends(Vec<u64>);

impl Ends {
    pub(super) fn new(journal: &FjallJournal) -> Check<Self> {
        Ok(Self(vec![written(journal)?]))
    }

    /// Remembers the end of the file if a batch was written.
    pub(super) fn note(&mut self, journal: &FjallJournal) -> Check {
        let end = written(journal)?;
        if self.0.last().is_some_and(|last| *last < end) {
            self.0.push(end);
        }
        Ok(())
    }

    /// How many batches production has not synced.
    pub(super) fn unsynced(&self, journal: &FjallJournal) -> usize {
        let batches = self.0.iter().skip(1);
        batches.filter(|end| **end > journal.synced_end()).count()
    }
}

fn written(journal: &FjallJournal) -> Check<u64> {
    Ok(journal.synced_end() + journal.unsynced_bytes()?)
}

/// A database that no other path uses.
pub(super) struct Own {
    dir: tempfile::TempDir,
}

impl Own {
    pub(super) fn new(dir: tempfile::TempDir) -> Self {
        Self { dir }
    }

    /// Cuts a copy in the middle of the first batch that is lost, and opens it.
    pub(super) fn lose(
        &self,
        journal: &FjallJournal,
        ends: &Ends,
        batches: usize,
    ) -> Check<(Self, FjallJournal, Ends)> {
        let (kept, lost) = ends.0.split_at(ends.0.len() - batches);
        let end = *kept.last().ok_or("no start")?;
        let synced = journal.synced_end();
        assert!(synced <= end, "the model takes a batch that was synced");
        let dir = tempfile::tempdir()?;
        copy(self.dir.path(), dir.path())?;
        let cut = lost.first().map_or(end, |next| end + (next - end) / 2);
        let mut file = std::fs::File::open(self.dir.path().join(FILE))?.take(cut);
        std::io::copy(
            &mut file,
            &mut std::fs::File::create(dir.path().join(FILE))?,
        )?;
        let journal = FjallJournal::open(dir.path(), None)?;
        journal.assume_synced(synced);
        Ok((Self { dir }, journal, Ends(kept.to_vec())))
    }
}

/// Everything but the journal file, which is many megabytes long.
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
