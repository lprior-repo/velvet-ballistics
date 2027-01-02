//! Small, independent certificate kernel for Flowlang 1.6.
//!
//! The kernel never searches and never calls a solver. Invalid, ambiguous, excessive,
//! or overflowing input is refused. It shares no code with `flowlang`.
#![forbid(unsafe_code)]

use std::fmt;

mod linear;
mod reader;
mod script;

pub mod float;
pub mod text;

/// The reason a script, goal, or certificate was not accepted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Syntax,
    Duplicate,
    Undeclared,
    Overflow,
    TooLarge,
    InvalidCertificate,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Syntax => "invalid syntax",
            Self::Duplicate => "duplicate declaration",
            Self::Undeclared => "undeclared name",
            Self::Overflow => "integer overflow",
            Self::TooLarge => "input or decision limit exceeded",
            Self::InvalidCertificate => "certificate does not prove the answer",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for Refusal {}

/// The only two answers for which the kernel accepts evidence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    Sat,
    Unsat,
}

/// Check a recorded answer against its script and certificate.
pub fn check(script_text: &str, expected: Answer, certificate: &str) -> Result<(), Refusal> {
    let parsed = script::parse(script_text)?;
    match expected {
        Answer::Sat => certificate::check_sat(&parsed, certificate),
        Answer::Unsat => certificate::check_unsat(&parsed, certificate),
    }
}

mod certificate;
