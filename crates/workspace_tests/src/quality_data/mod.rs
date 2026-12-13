//! `quality-data`: contract-backed AI context, required-test plan, plan
//! traceability, and evidence bundle checks. Every failure is reported as
//! YAML with `status: error` and a nonzero exit; no path reports empty success.

pub(crate) mod args;
pub(crate) mod beads;
pub(crate) mod context;
pub(crate) mod evidence;
pub(crate) mod nextest;
pub(crate) mod registry;
pub(crate) mod test_plan;

use std::ffi::OsString;

use serde_yaml::Value;

/// Failure kinds. `Usage` exits 2, `Gate` exits 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Usage,
    Gate,
}

#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) kind: Kind,
    pub(crate) detail: String,
}

impl Failure {
    pub(crate) fn usage(detail: impl Into<String>) -> Self {
        Self {
            kind: Kind::Usage,
            detail: detail.into(),
        }
    }

    pub(crate) fn gate(detail: impl Into<String>) -> Self {
        Self {
            kind: Kind::Gate,
            detail: detail.into(),
        }
    }

    pub(crate) fn exit_code(&self) -> u8 {
        match self.kind {
            Kind::Usage => 2,
            Kind::Gate => 1,
        }
    }

    pub(crate) fn to_value(&self) -> Value {
        let mut map = serde_yaml::Mapping::new();
        map.insert(key("status"), key("error"));
        map.insert(key("detail"), key(&self.detail));
        Value::Mapping(map)
    }
}

/// Parses argv, runs the subcommand, and returns the process exit code with
/// the YAML document to print.
pub(crate) fn run(argv: Vec<OsString>) -> (u8, Value) {
    let outcome = args::parse(argv).and_then(|parsed| {
        if parsed.emit != args::EMIT_YAML {
            return Err(Failure::usage(format!(
                "unsupported --emit value: {}",
                parsed.emit
            )));
        }
        dispatch(&parsed.root, parsed.command)
    });
    match outcome {
        Ok(value) => (0, value),
        Err(failure) => (failure.exit_code(), failure.to_value()),
    }
}

fn dispatch(root: &str, command: args::Command) -> Result<Value, Failure> {
    match command {
        args::Command::AiContext { krate, topic } => context::run(root, &krate, &topic),
        args::Command::TestPlan { selector } => test_plan::run(root, selector),
        args::Command::AiPlan { bead } => beads::run_plan(root, &bead),
        args::Command::AiEvidence { bead } => evidence::run(root, &bead),
    }
}

pub(crate) fn key(text: &str) -> Value {
    Value::String(text.to_owned())
}

pub(crate) fn count(n: usize) -> Value {
    Value::Number(serde_yaml::Number::from(
        u64::try_from(n).unwrap_or(u64::MAX),
    ))
}

pub(crate) fn ok_map(entries: Vec<(&str, Value)>) -> Value {
    let mut map = serde_yaml::Mapping::new();
    map.insert(key("status"), key("pass"));
    for (name, value) in entries {
        map.insert(key(name), value);
    }
    Value::Mapping(map)
}
