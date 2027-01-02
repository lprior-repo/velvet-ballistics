//! Specification-facing interpreter for the shared Flow syntax tree.
//!
//! Production engines consume the checked artifact's numeric tables.  This
//! interpreter deliberately resolves declarations only while loading a program;
//! it is the independent reference used by deterministic simulation.
use crate::ast::Program;
use super::runtime::{Fault, Refusal};

/// A loaded reference program. Execution state is kept per run, not here.
#[derive(Clone, Debug)]
pub struct Interpreter {
    program: Program,
}

impl Interpreter {
    #[must_use]
    pub fn new(program: Program) -> Self {
        Self { program }
    }

    #[must_use]
    pub fn program(&self) -> &Program {
        &self.program
    }
}

/// Why a source program or run could not be started by the reference loader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    Syntax,
    UnknownGraph,
    UnknownState,
    InvalidProgram,
    Refused(Refusal),
    Fault(Fault),
}
