//! For tests: how far the journal file is synced, and a power loss that takes the rest.
//! The end is read from the file right behind the sync and not from what the caller asked
//! for: fjall keeps a batch without a sync in its own buffer, so a commit that only says
//! that it syncs does not move the end.

use super::Disk;
use crate::FjallJournal;
use fjall::{Database, PersistMode};
use std::io::{ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const FIRST: &str = "0.jnl";
const SECOND: &str = "1.jnl";
const BLOCK: usize = 64 * 1024;

pub(super) struct SyncedEnd {
    file: PathBuf,
    end: AtomicU64,
}

impl SyncedEnd {
    /// What a database finds when it is opened counts as synced: a test that opens one
    /// again takes the rest away first, or says how much is safe.
    pub(super) fn new(directory: &Path) -> Self {
        let file = directory.join(FIRST);
        let end = AtomicU64::new(written_end(&file, 0).unwrap_or_default());
        Self { file, end }
    }

    pub(super) fn cover(&self) {
        let known = self.end.load(Ordering::SeqCst);
        if let Ok(end) = written_end(&self.file, known) {
            self.end.store(end, Ordering::SeqCst);
        }
    }
}

impl Disk {
    pub(crate) fn synced_end(&self) -> u64 {
        self.synced.end.load(Ordering::SeqCst)
    }

    /// The bytes that a power loss may take.
    pub(crate) fn unsynced_bytes(&self, database: &Database) -> Result<u64> {
        database
            .persist(PersistMode::Buffer)
            .map_err(std::io::Error::other)?;
        refuse_second_file(&self.synced.file)?;
        let synced = self.synced_end();
        Ok(written_end(&self.synced.file, synced)?.saturating_sub(synced))
    }
}

impl FjallJournal {
    /// The end of what a sync has covered in the journal file.
    pub fn synced_end(&self) -> u64 {
        self.disk.synced_end()
    }

    /// For a database that was opened again without the loss of what was not synced.
    pub fn assume_synced(&self, end: u64) {
        self.disk.synced.end.store(end, Ordering::SeqCst);
    }

    pub fn unsynced_bytes(&self) -> Result<u64> {
        self.disk.unsynced_bytes(&self.database)
    }
}

/// Cuts everything off the journal file of a closed database that lies behind `end`.
pub fn lose_power(directory: &Path, end: u64) -> Result<()> {
    let file = directory.join(FIRST);
    refuse_second_file(&file)?;
    let file = std::fs::OpenOptions::new().write(true).open(file)?;
    if file.metadata()?.len() < end {
        return Err(std::io::Error::other("the file is shorter than its sync"));
    }
    file.set_len(end)
}

fn refuse_second_file(first: &Path) -> Result<()> {
    if first.with_file_name(SECOND).try_exists()? {
        return Err(std::io::Error::other("a second journal file was begun"));
    }
    Ok(())
}

/// Fjall fills many megabytes with zeros in advance, and the last byte of a batch is not
/// a zero. `from` is at or in front of the end.
fn written_end(file: &Path, from: u64) -> Result<u64> {
    let mut file = match std::fs::File::open(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        file => file?,
    };
    file.seek(SeekFrom::Start(from))?;
    let (mut start, mut end) = (from, from);
    let mut block = Vec::with_capacity(BLOCK);
    let limit = u64::try_from(BLOCK).map_err(std::io::Error::other)?;
    loop {
        block.clear();
        let read = file.by_ref().take(limit).read_to_end(&mut block)?;
        let Some(last) = block.iter().rposition(|byte| *byte != 0) else {
            return Ok(end);
        };
        let used = u64::try_from(last).map_err(std::io::Error::other)?;
        end = start.saturating_add(used).saturating_add(1);
        start = start.saturating_add(u64::try_from(read).map_err(std::io::Error::other)?);
    }
}
