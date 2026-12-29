#![forbid(unsafe_code)]

#[path = "failure_cuts/delayed_retry.rs"]
mod delayed_retry;
#[path = "failure_cuts/operator_retry.rs"]
mod operator_retry;
#[path = "failure_cuts/retry.rs"]
mod retry;
#[path = "failure_cuts/retry_damage.rs"]
mod retry_damage;
#[path = "failure_cuts/routing.rs"]
mod routing;
#[path = "failure_cuts/support.rs"]
mod support;

#[path = "failure_cuts/retry_suffix.rs"]
mod retry_suffix;
