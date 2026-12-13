use std::process::Command;

use serde_json::Value as JsonValue;

use super::Failure;
use super::registry::{EvidenceTarget, TestEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Runnable,
    Ignored,
    Absent,
    Ambiguous,
}

impl Presence {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Presence::Runnable => "runnable",
            Presence::Ignored => "ignored",
            Presence::Absent => "absent",
            Presence::Ambiguous => "ambiguous",
        }
    }

    pub(crate) fn is_runnable(self) -> bool {
        self == Presence::Runnable
    }
}

#[derive(Debug)]
struct Listed {
    package: String,
    binary: String,
    testcase: String,
    ignored: bool,
}

pub(crate) struct Listing {
    entries: Vec<Listed>,
}

impl Listing {
    pub(crate) fn load(root: &str) -> Result<Self, Failure> {
        let output = Command::new("cargo")
            .current_dir(root)
            .args([
                "nextest",
                "list",
                "--workspace",
                "--all-features",
                "--message-format",
                "json",
            ])
            .output()
            .map_err(|e| Failure::gate(format!("cannot run cargo nextest list: {e}")))?;
        if !output.status.success() {
            return Err(Failure::gate(format!(
                "cargo nextest list failed: {}",
                last_lines(&output.stderr)
            )));
        }
        let document: JsonValue = serde_json::from_slice(&output.stdout)
            .map_err(|e| Failure::gate(format!("nextest list output is not JSON: {e}")))?;
        let suites = document
            .get("rust-suites")
            .and_then(JsonValue::as_object)
            .ok_or_else(|| Failure::gate("nextest list output has no rust-suites object"))?;
        let mut entries = Vec::new();
        for (binary, suite) in suites {
            let package = suite
                .get("package-name")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| {
                    Failure::gate(format!("nextest suite {binary} has no package-name"))
                })?;
            let target = suite
                .get("binary-name")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| {
                    Failure::gate(format!("nextest suite {binary} has no binary-name"))
                })?;
            let cases = suite
                .get("testcases")
                .and_then(JsonValue::as_object)
                .ok_or_else(|| Failure::gate(format!("nextest suite {binary} has no testcases")))?;
            for (name, case) in cases {
                let ignored = case
                    .get("ignored")
                    .and_then(JsonValue::as_bool)
                    .ok_or_else(|| {
                        Failure::gate(format!("nextest testcase {name} has no ignored flag"))
                    })?;
                entries.push(Listed {
                    package: package.to_owned(),
                    binary: target.to_owned(),
                    testcase: name.to_owned(),
                    ignored,
                });
            }
        }
        Ok(Self { entries })
    }

    pub(crate) fn presence(&self, test: &TestEntry) -> Presence {
        let full_name = test.full_name();
        let (target, case) = match test.evidence_target {
            EvidenceTarget::Binary => (None, full_name.as_str()),
            EvidenceTarget::Suite => {
                let Some((target, case)) = full_name.split_once("::") else {
                    return Presence::Absent;
                };
                (Some(target), case)
            }
        };
        let hits: Vec<&Listed> = self
            .entries
            .iter()
            .filter(|e| {
                e.package == test.krate
                    && e.testcase == case
                    && target.is_none_or(|t| t == e.binary)
            })
            .collect();
        match hits.as_slice() {
            [] => Presence::Absent,
            [only] if only.ignored => Presence::Ignored,
            [_] => Presence::Runnable,
            _ => Presence::Ambiguous,
        }
    }
}

fn last_lines(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut tail: Vec<&str> = text.lines().rev().take(6).collect();
    tail.reverse();
    tail.join(" | ")
}
