//! Command line. Exit codes: 0 accepted, 1 refused, 2 usage, 3 unreadable input, 4 no verdict.

/// Runs `flow` with the arguments after the program name and returns the exit code.
#[must_use]
pub fn run(_args: &[String]) -> u8 {
    4
}
