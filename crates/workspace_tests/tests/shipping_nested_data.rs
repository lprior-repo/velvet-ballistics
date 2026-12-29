#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "vb_f2_nested_matrix/source.rs"]
mod source;

#[path = "shipping_nested_data/cells.rs"]
mod cells;
#[path = "shipping_nested_data/collect_corruption.rs"]
mod collect_corruption;
#[path = "shipping_nested_data/flow.rs"]
mod flow;
#[path = "shipping_nested_data/legacy_terminal.rs"]
mod legacy_terminal;
#[path = "shipping_nested_data/support.rs"]
mod support;
#[path = "shipping_nested_data/collect_lifetime.rs"]
mod collect_lifetime;
