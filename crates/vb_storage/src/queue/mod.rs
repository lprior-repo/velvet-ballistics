#![forbid(unsafe_code)]

mod batch;
mod writer;

#[cfg(test)]
mod tests;

pub use batch::BatchBuilder;
pub use writer::JournalWriterQueue;
