#![forbid(unsafe_code)]

use std::time::Instant;

use vb_core::action::ActionTicket;
use vb_core::frame::StepState;
use vb_core::ids::{RunId, StepIdx};

use crate::shard::types::{PendingTimerKind, RunState, Shard};

include!("snapshot_chunks/chunk_001_boundary_types.rs");
include!("snapshot_chunks/chunk_002_shard_impl.rs");
