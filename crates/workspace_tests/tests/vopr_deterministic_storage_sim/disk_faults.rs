//! Raw keyspace corruption helper for on-disk fault injection: writes mutated
//! wire bytes directly into a Fjall keyspace while the journal is closed.

use std::path::Path;

use super::*;
use vb_storage::keyspace_options_for;

pub(crate) fn inject_raw_keyspace_corruption(
    path: &Path,
    keyspace_name: &str,
    profile: KeyspaceProfile,
    key: &[u8],
    corrupted_bytes: Vec<u8>,
) -> SimResult {
    let database = fjall::Database::builder(path).open()?;
    let ks = database.keyspace(keyspace_name, || keyspace_options_for(profile))?;
    ks.insert(key.to_vec(), corrupted_bytes)?;
    database.persist(fjall::PersistMode::SyncAll)?;
    Ok(())
}
