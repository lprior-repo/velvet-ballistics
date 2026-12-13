//! JSON report model and pass/fail verdicts.

use serde::Serialize;

use super::heaptrack::Profile;
use super::probes::{ProbeSpec, Role};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    Pass,
    Fail,
}

#[derive(Debug, Serialize)]
pub(crate) struct ProbeReport {
    pub(crate) test: &'static str,
    pub(crate) marker: &'static str,
    pub(crate) role: Role,
    pub(crate) test_passed: bool,
    pub(crate) allocations: u64,
    pub(crate) verdict: Verdict,
}

impl ProbeReport {
    pub(crate) fn new(spec: &ProbeSpec, profile: Profile) -> Self {
        let expectation_met = match spec.role {
            Role::Hot => profile.allocations == 0,
            Role::PositiveControl => profile.allocations >= 1,
        };
        let verdict = if profile.test_passed && expectation_met {
            Verdict::Pass
        } else {
            Verdict::Fail
        };
        Self {
            test: spec.test,
            marker: spec.marker,
            role: spec.role,
            test_passed: profile.test_passed,
            allocations: profile.allocations,
            verdict,
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Report {
    pub(crate) suite: &'static str,
    pub(crate) verdict: Verdict,
    pub(crate) probes: Vec<ProbeReport>,
}

impl Report {
    /// Passes only when at least one probe ran and every probe passed.
    pub(crate) fn hotpath(probes: Vec<ProbeReport>) -> Self {
        let verdict = if !probes.is_empty() && probes.iter().all(|p| p.verdict == Verdict::Pass) {
            Verdict::Pass
        } else {
            Verdict::Fail
        };
        Self {
            suite: "hotpath",
            verdict,
            probes,
        }
    }
}
