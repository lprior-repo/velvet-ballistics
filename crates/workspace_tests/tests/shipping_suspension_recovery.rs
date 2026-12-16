#![forbid(unsafe_code)]

#[path = "shipping_suspension_recovery/support.rs"]
mod support;

#[path = "shipping_suspension_recovery/routing.rs"]
mod routing;

#[path = "shipping_suspension_recovery/handlers.rs"]
mod handlers;

#[path = "shipping_suspension_recovery/handler_prefix.rs"]
mod handler_prefix;

#[path = "shipping_suspension_recovery/fallback.rs"]
mod fallback;

#[path = "shipping_suspension_recovery/ask.rs"]
mod ask;

#[path = "shipping_suspension_recovery/refusals.rs"]
mod refusals;

#[path = "shipping_suspension_recovery/timer_preflight.rs"]
mod timer_preflight;
