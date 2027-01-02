//! Small command boundary between strict argument parsing and compiler phases.

use crate::diag::Finding;

use super::{args::Command, counts::GraphCounts, exit::Exit};

/// The complete output of one command, before it reaches a stream or artifact file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) stdout: Vec<u8>,
    pub(crate) artifact: Option<Vec<u8>>,
    /// Counts emitted by phase 2, in the canonical graph order supplied by the phase.
    /// `None` means that phase 2 has not produced counts.
    pub(crate) counts: Option<Vec<GraphCounts>>,
}

/// A phase failure, including any diagnostics and counts already available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) exit: Exit,
    pub(crate) findings: Vec<Finding>,
    pub(crate) counts: Option<Vec<GraphCounts>>,
}

impl Failure {
    pub(crate) fn input() -> Self {
        Self {
            exit: Exit::Input,
            findings: Vec::new(),
            counts: None,
        }
    }

    pub(crate) fn no_verdict() -> Self {
        Self {
            exit: Exit::NoVerdict,
            findings: Vec::new(),
            counts: None,
        }
    }
}

/// Byte-oriented command operations. The production adapter calls the phase modules;
/// tests replace this trait with a fake so command behavior is tested independently.
pub(crate) trait Phases {
    fn execute(
        &mut self,
        command: &Command,
        source: &[u8],
        contract: &[u8],
    ) -> Result<Outcome, Failure>;
}

/// No compiler phase is connected yet. This fails closed instead of claiming success.
pub(crate) struct Unavailable;

impl Phases for Unavailable {
    fn execute(
        &mut self,
        _command: &Command,
        _source: &[u8],
        _contract: &[u8],
    ) -> Result<Outcome, Failure> {
        Err(Failure::no_verdict())
    }
}
