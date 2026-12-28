#[path = "../../crates/vb_storage/src/journal/emergency_deny/marker.rs"]
mod marker;

use marker::Marker;
use vstd::prelude::*;

verus! {

pub enum Change {
    /// An operator turns the deny on.
    Activate,
    /// Something else writes the row, or damages it.
    Overwrite(Vec<u8>),
}

/// The deny is turned on, and the row is written any number of times after
/// that. A reader sees the deny or an error, never that the deny is off.
fn stays(version: u8, changes: Vec<Change>) -> (out: Marker)
    ensures !(out is Missing), changes@.len() == 0 ==> out is Active,
{
    let mut row: Vec<u8> = vec![version];
    let mut i: usize = 0;
    while i < changes.len()
        invariant i <= changes@.len(), changes@.len() == 0 ==> row@ == seq![version],
        decreases changes@.len() - i,
    {
        row = match &changes[i] {
            Change::Activate => vec![version],
            Change::Overwrite(bytes) => bytes.clone(),
        };
        i += 1;
    }
    marker::read(Some(row.as_slice()), version)
}

/// Off means that the row is missing, and nothing else means it.
fn off(row: Option<&[u8]>, version: u8) -> (out: bool)
    ensures out == (row is None),
{
    matches!(marker::read(row, version), Marker::Missing)
}

}
