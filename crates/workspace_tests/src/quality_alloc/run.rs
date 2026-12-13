use super::error::AllocCheckError;
use super::probes;
use super::profile;
use super::report::{ProbeReport, Report};

pub(crate) fn hotpath() -> Result<Report, AllocCheckError> {
    let exe = probes::locate_executable()?;
    let mut reports = Vec::with_capacity(probes::SPECS.len());
    for spec in probes::SPECS {
        let profile = profile::profile(&exe, spec.test, spec.marker)?;
        reports.push(ProbeReport::new(spec, profile));
    }
    Ok(Report::hotpath(reports))
}
