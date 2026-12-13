//! Probe registry and cargo test-executable discovery.
//!
//! Every marker name must match an `#[inline(never)]` function in
//! `tests/quality_alloc_probe.rs`.

use std::path::PathBuf;
use std::process::Command;

use serde::Serialize;
use serde_json::Value;

use super::error::AllocCheckError;
use super::process::run;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Role {
    /// Allocations under the marker must be zero.
    Hot,
    /// Allocations under the marker must be at least one, proving capture and symbol resolution.
    PositiveControl,
}

#[derive(Debug)]
pub(crate) struct ProbeSpec {
    pub(crate) test: &'static str,
    pub(crate) marker: &'static str,
    pub(crate) role: Role,
}

pub(crate) const SPECS: &[ProbeSpec] = &[
    ProbeSpec {
        test: "hot_transition_probe",
        marker: "qa_marker_hot_transition",
        role: Role::Hot,
    },
    ProbeSpec {
        test: "hot_expr_probe",
        marker: "qa_marker_hot_expr",
        role: Role::Hot,
    },
    ProbeSpec {
        test: "hot_ipc_header_probe",
        marker: "qa_marker_hot_ipc_header",
        role: Role::Hot,
    },
    ProbeSpec {
        test: "positive_control_probe",
        marker: "qa_marker_positive_control",
        role: Role::PositiveControl,
    },
];

/// Builds the probe test target and returns its test executable path.
pub(crate) fn locate_executable() -> Result<PathBuf, AllocCheckError> {
    let output = run(
        "cargo",
        Command::new("cargo")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "test",
                "--no-run",
                "--message-format=json",
                "-p",
                "velvet-ballistics-workspace-tests",
                "--test",
                "quality_alloc_probe",
            ]),
    )?;
    if !output.status.success() {
        return Err(AllocCheckError::CargoBuild {
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut executable = None;
    for line in stdout.lines() {
        let message: Value =
            serde_json::from_str(line).map_err(|source| AllocCheckError::CargoJson { source })?;
        if is_probe_test_artifact(&message) {
            executable = message
                .get("executable")
                .and_then(Value::as_str)
                .map(PathBuf::from);
        }
    }
    executable.ok_or(AllocCheckError::ExecutableNotFound)
}

fn is_probe_test_artifact(message: &Value) -> bool {
    message.get("reason").and_then(Value::as_str) == Some("compiler-artifact")
        && message.pointer("/target/name").and_then(Value::as_str) == Some("quality_alloc_probe")
        && message.pointer("/profile/test").and_then(Value::as_bool) == Some(true)
}
