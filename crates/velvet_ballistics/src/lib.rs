#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "../tests/support/test_assertions.rs"]
mod test_assertions;
#[cfg(test)]
mod test_assertion_tests;

pub(crate) mod agent_context;
pub mod cli_postcard;
mod command_registry;
pub mod commands_diff;
pub mod commands_incident;
pub(crate) mod exit_code;

pub mod lifecycle;
pub mod naming_scan;
pub mod status;
