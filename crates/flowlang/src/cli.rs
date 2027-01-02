//! Command line. Exit codes: 0 accepted, 1 refused, 2 usage, 3 unreadable input, 4 no verdict.

mod args;
mod counts;
mod exit;
mod files;
mod findings;
mod phases;
mod run;

pub use run::run;
