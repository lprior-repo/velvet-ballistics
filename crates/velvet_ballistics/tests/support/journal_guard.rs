//! A spawned child inherits the runner's journal locks until exec closes its
//! descriptors. A sibling test can otherwise get ProcessLockHeld after drop.
//!
//! Each integration binary has its own mutex. Guard every spawn when only
//! children reopen journals. For in-process reopens, guard each entire test.

use std::io;
use std::sync::{Mutex, MutexGuard};

pub(crate) fn acquire() -> io::Result<MutexGuard<'static, ()>> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .map_err(|_| io::Error::other("journal test lock poisoned"))
}
