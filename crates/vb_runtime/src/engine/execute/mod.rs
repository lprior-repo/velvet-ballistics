#![forbid(unsafe_code)]

mod budget;
mod concurrent_support;
mod dispatch;
mod handlers;
mod handlers_compound;
pub(crate) mod handlers_concurrent;
mod handlers_concurrent_foreach;
mod handlers_suspend;
mod lane_limits;
mod signals;

pub use dispatch::execute_node_full;
pub(crate) use dispatch::{NodeDispatchContext, execute_node_deferred};
