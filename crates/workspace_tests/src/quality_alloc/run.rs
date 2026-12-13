//! Orchestrates the hotpath suite: locate the probe executable, profile each
//! probe test, and assemble the report.

use super::error::AllocCheckError;
use super::heaptrack;
use super::probes;
use super::report::{ProbeReport, Report};

/// Profiles every registered probe and returns the suite report.
pub(crate) fn hotpath() -> Result<Report, AllocCheckError> {
    let exe = probes::locate_executable()?;
    let mut reports = Vec::with_capacity(probes::SPECS.len());
    for spec in probes::SPECS {
        let profile = heaptrack::profile(&exe, spec.test, spec.marker)?;
        reports.push(ProbeReport::new(spec, profile));
    }
    Ok(Report::hotpath(reports))
}
