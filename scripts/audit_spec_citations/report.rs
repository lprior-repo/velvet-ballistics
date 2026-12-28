use std::io::{self, Write};

pub struct FileReport {
    pub name: String,
    pub checks: usize,
    pub failures: Vec<String>,
}

pub fn update_report(
    reports: &mut Vec<FileReport>,
    name: String,
    checks: usize,
    failures: Vec<String>,
) {
    if let Some(report) = reports.iter_mut().find(|report| report.name == name) {
        report.checks = checks;
        report.failures = failures;
    } else {
        reports.push(FileReport {
            name,
            checks,
            failures,
        });
    }
}

pub fn write_report(
    reports: &[FileReport],
    checks: usize,
    failures: &[String],
) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    for report in reports {
        writeln!(
            stdout,
            "{}: {} checks, {} failures",
            report.name,
            report.checks,
            report.failures.len()
        )
        .map_err(|error| format!("cannot write report: {error}"))?;
    }
    writeln!(
        stdout,
        "TOTAL: {checks} checks, {} failures",
        failures.len()
    )
    .map_err(|error| format!("cannot write report: {error}"))?;
    for failure in failures {
        writeln!(stdout, "FAIL {failure}")
            .map_err(|error| format!("cannot write report: {error}"))?;
    }
    Ok(())
}

pub fn report_error(code: i32, message: &str) -> i32 {
    let mut stderr = io::stderr().lock();
    match writeln!(stderr, "{message}") {
        Ok(()) => code,
        Err(_) => 3,
    }
}
