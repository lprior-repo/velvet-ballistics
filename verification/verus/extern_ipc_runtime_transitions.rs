//   - `RuntimeEvent` (9-variant enum)                 <- crates/vb_runtime/src/shard/types/runtime_state.rs:20-30
//   - `RuntimeEvent::is_terminal()`                   <- crates/vb_runtime/src/shard/types/runtime_state.rs:34-39
//   - `RuntimeEvent::is_resumable()`                  <- crates/vb_runtime/src/shard/types/runtime_state.rs:42-47
//   - `RuntimeState` (5-variant enum)                 <- crates/vb_runtime/src/shard/types/runtime_state.rs:3-9
//   - `RuntimeState::is_resumable()`                  <- crates/vb_runtime/src/shard/types/runtime_state.rs:13-15
//   - `AggregateResourceCapacity`                     <- crates/vb_core/src/budget/aggregate.rs:43-70
//   - `AggregateResourceUsage`                        <- crates/vb_core/src/budget/aggregate.rs:73-98
//   - `ShardStatus` (13-field struct)                 <- crates/vb_runtime/src/shard/types/shard.rs:59-75
//   - `ShardHealth` (2-variant enum)                  <- crates/vb_runtime/src/shard/types/shard.rs:79-82
//   - `MAX_COMMAND_QUEUE_CAPACITY = 65_536`           <- crates/vb_runtime/src/shard/types/command_queue.rs:1
//   - `ShardCommandQueue` (capacity/depth struct)     <- crates/vb_runtime/src/shard/types/command_queue.rs:9-16
//   - `PendingTimerKind` (2-variant enum)             <- crates/vb_runtime/src/shard/types/pending_timer.rs:5-8
//   - `TimerEntry` (4-field struct)                   <- crates/vb_runtime/src/shard/timer_wheel.rs:15-20
//   - `TimerWheel`                                    <- crates/vb_runtime/src/shard/timer_wheel.rs:28-33
//   - `TimerWheel::new`                               <- crates/vb_runtime/src/shard/timer_wheel.rs:37-44
//   - `TimerWheel::cancel`                            <- crates/vb_runtime/src/shard/timer_wheel.rs:75-86
//   - `TimerWheel::fire_expired`                      <- crates/vb_runtime/src/shard/timer_wheel.rs:88-108
//   - `TimerWheel::len`                               <- crates/vb_runtime/src/shard/timer_wheel.rs:123-125
//   - `TimerWheel::get_kind`                          <- crates/vb_runtime/src/shard/timer_wheel.rs:128-130
//   - `RuntimePolicy` (3-variant enum)                <- crates/vb_core/src/policy.rs:128-132
//   - `RunAdmission` (current ten-field admission record with direct Serde encoding)
//                                                    <- crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/ipc_runtime_transitions_production.rs"]
pub mod production_inner;

}
pub use production_inner::*;
