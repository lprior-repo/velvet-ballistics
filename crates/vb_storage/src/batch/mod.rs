#![forbid(unsafe_code)]
mod action_index;
mod append_event;
mod artifact_acceptance;
mod commit;
mod emergency_deny;
mod index_putters;
mod inputs;
mod putters;
mod types;
mod writer_queue;
pub use types::{DEFAULT_JOURNAL_BATCH_BYTE_LIMIT, JournalWriteBatch};
pub use writer_queue::{JournalWriterQueue, MAX_BATCH_COUNT};
#[cfg(test)]
#[path = "tests.rs"]
mod tests;
