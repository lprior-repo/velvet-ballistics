//! Certificate generation for solver answers.
//!
//! Z3 decides a goal. These routines only construct evidence; the test checker below and the
//! separate `flow_kernel` implementation decide whether that evidence is valid.

mod linear;
mod model;
mod rational;
mod sexpr;
mod tree;

pub use model::sat_model;
pub use tree::unsat_tree;

use std::fmt;

/// A malformed model, an invalid goal, exhausted fuel, or arithmetic overflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CertError {
    Script(super::lia::ScriptError),
    Solver(super::solver::SolverError),
    InvalidModel,
    ModelMismatch,
    NotUnsat,
    Unbounded,
    Fuel,
    Arithmetic,
    TooLarge,
}

impl fmt::Display for CertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Script(_) => "invalid script",
            Self::Solver(_) => "solver process failed",
            Self::InvalidModel => "malformed solver model",
            Self::ModelMismatch => "model does not satisfy the script",
            Self::NotUnsat => "the script is not unsatisfiable",
            Self::Unbounded => "an integer variable has no finite projected bound",
            Self::Fuel => "certificate search exhausted its fuel",
            Self::Arithmetic => "exact arithmetic overflowed",
            Self::TooLarge => "certificate search exceeded its size bound",
        })
    }
}

impl std::error::Error for CertError {}

impl From<super::lia::ScriptError> for CertError {
    fn from(error: super::lia::ScriptError) -> Self {
        Self::Script(error)
    }
}

impl From<super::solver::SolverError> for CertError {
    fn from(error: super::solver::SolverError) -> Self {
        Self::Solver(error)
    }
}

impl From<()> for CertError {
    fn from(_: ()) -> Self {
        Self::Arithmetic
    }
}

impl From<rational::Arithmetic> for CertError {
    fn from(_: rational::Arithmetic) -> Self {
        Self::Arithmetic
    }
}

#[cfg(test)]
mod tests;
