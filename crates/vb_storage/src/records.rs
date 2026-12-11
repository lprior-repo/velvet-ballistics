#![forbid(unsafe_code)]
//! Durable record types for storage.

mod index;
mod kind;
mod kind_magic;
mod status;
mod structs;

pub use index::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord};
pub use kind::RecordKind;
pub use status::{
    KnownRunHeaderStatus, RunHeaderStatus, RunHeaderStatusClass, UnknownRunHeaderStatus,
};
pub use structs::{BlobRecord, CompiledIrRecord, RunHeaderRecord, WorkflowSourceRecord};
