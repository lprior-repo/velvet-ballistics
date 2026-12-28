//! The end of a server by a power loss: it takes every row that no sync has covered. A
//! strict journal answers behind the sync, so nothing that it answered may be missing.

use super::tlc_paths::Check;
use std::path::Path;
use std::sync::Arc;
use vb_storage::FjallJournal;

/// The runtime has to be gone. The journal file ends behind its last sync after this.
pub(crate) fn lose(dir: &Path, db: Arc<FjallJournal>) -> Check {
    let db = Arc::into_inner(db).ok_or("somebody still holds the journal")?;
    let end = db.synced_end();
    drop(db);
    Ok(vb_storage::lose_power(dir, end)?)
}

/// What a strict server has answered is on the disk.
pub(crate) fn assert_synced(db: &FjallJournal) -> Check {
    match db.unsynced_bytes()? {
        0 => Ok(()),
        bytes => Err(format!("{bytes} bytes were answered without a sync").into()),
    }
}
