use crate::args::{
    ActionRegistryMode, Command, DurabilityMode, EmitTarget, OutputFormat, ParseError, StepTarget,
    VerifyProfile, parse_args,
};
use crate::commands_journal::TraceStatus;
use std::ffi::OsString;
use std::path::PathBuf;

fn args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(|part| OsString::from(*part)).collect()
}

mod agent_context_metadata;
mod audit_edge_cases;
mod parse_answer;
mod parse_misc;
mod parse_misc2;
mod parse_other;
mod parse_run;
mod parse_workflow;
mod property_laws;

mod checkpoint;
