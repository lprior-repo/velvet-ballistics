// `FjallJournal::append_strict` (crates/vb_storage/src/journal/append.rs:38-60)
// + `JournalWriteBatch::{strict, commit}` (batch/commit.rs:5-19) +
// (crates/vb_storage/src/error/mod.rs:19-204), with minimal substitutions (spec-mode type
//   fjall 3.1.13 `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:100-184` (WriteBatch::commit, re-exported
//   as OwnedWriteBatch at `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/lib.rs:147`) has four Err exits —
//   `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/journal/writer.rs:220-225` (sync_all()). So commit() Err ⇒ no
//     at crates/vb_storage/src/edge_case_tests.rs:68
#![forbid(unsafe_code)]
#![allow(dead_code)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/vb_6da68_append_strict_production.rs"]
pub mod production_inner;

}
pub use production_inner::{SpecFjallJournal, SpecJournalError, SpecJournalEvent};
