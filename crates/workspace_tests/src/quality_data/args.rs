//! argv parsing. Unknown flags, missing values, and malformed ids are usage
//! failures; nothing is defaulted silently except `--root` and `--emit`.

use std::collections::BTreeMap;
use std::ffi::OsString;

use super::Failure;

pub(crate) const EMIT_YAML: &str = "yaml";
const DEFAULT_ROOT: &str = ".";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PhaseSelector {
    Phase(u32),
    Missing,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    AiContext { krate: String, topic: String },
    TestPlan { selector: PhaseSelector },
    AiPlan { bead: String },
    AiEvidence { bead: String },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Args {
    pub(crate) root: String,
    pub(crate) emit: String,
    pub(crate) command: Command,
}

pub(crate) fn parse(argv: Vec<OsString>) -> Result<Args, Failure> {
    let words = argv
        .into_iter()
        .map(|os| {
            os.into_string()
                .map_err(|_| Failure::usage("non-UTF-8 argument"))
        })
        .collect::<Result<Vec<String>, Failure>>()?;
    let (subcommand, rest) = words.split_first().ok_or_else(|| Failure::usage(USAGE))?;
    let flags = collect_flags(rest)?;
    let root = flags
        .get("--root")
        .cloned()
        .unwrap_or_else(|| DEFAULT_ROOT.to_owned());
    let emit = flags
        .get("--emit")
        .cloned()
        .unwrap_or_else(|| EMIT_YAML.to_owned());
    let command = match subcommand.as_str() {
        "ai-context" => {
            allow(&flags, &["--crate", "--topic"])?;
            Command::AiContext {
                krate: required_name(&flags, "--crate")?,
                topic: required_name(&flags, "--topic")?,
            }
        }
        "test-plan" => {
            allow(&flags, &["--phase", "--missing"])?;
            Command::TestPlan {
                selector: selector(&flags)?,
            }
        }
        "ai-plan" => {
            allow(&flags, &["--bead"])?;
            Command::AiPlan {
                bead: bead_id(&flags)?,
            }
        }
        "ai-evidence" => {
            allow(&flags, &["--bead"])?;
            Command::AiEvidence {
                bead: bead_id(&flags)?,
            }
        }
        other => {
            return Err(Failure::usage(format!(
                "unknown subcommand: {other}\n{USAGE}"
            )));
        }
    };
    Ok(Args {
        root,
        emit,
        command,
    })
}

const USAGE: &str = "usage: quality-data <ai-context --crate C --topic T | test-plan (--phase N | --missing) | ai-plan --bead ID | ai-evidence --bead ID> [--root DIR] [--emit yaml]";

/// Boolean flags take no value; every other flag consumes the next word.
fn collect_flags(rest: &[String]) -> Result<BTreeMap<String, String>, Failure> {
    let mut flags = BTreeMap::new();
    let mut words = rest.iter();
    while let Some(flag) = words.next() {
        if !flag.starts_with("--") {
            return Err(Failure::usage(format!("unexpected argument: {flag}")));
        }
        let value = if flag == "--missing" {
            "true".to_owned()
        } else {
            words
                .next()
                .cloned()
                .ok_or_else(|| Failure::usage(format!("{flag} requires a value")))?
        };
        if flags.insert(flag.clone(), value).is_some() {
            return Err(Failure::usage(format!("duplicate flag: {flag}")));
        }
    }
    Ok(flags)
}

fn allow(flags: &BTreeMap<String, String>, allowed: &[&str]) -> Result<(), Failure> {
    const GLOBAL: &[&str] = &["--root", "--emit"];
    for name in flags.keys() {
        let known = allowed.contains(&name.as_str()) || GLOBAL.contains(&name.as_str());
        if !known {
            return Err(Failure::usage(format!(
                "flag {name} not valid for this subcommand"
            )));
        }
    }
    Ok(())
}

fn required_name(flags: &BTreeMap<String, String>, flag: &str) -> Result<String, Failure> {
    match flags.get(flag) {
        Some(value) if !value.trim().is_empty() => Ok(value.trim().to_owned()),
        _ => Err(Failure::usage(format!("{flag} is required"))),
    }
}

fn selector(flags: &BTreeMap<String, String>) -> Result<PhaseSelector, Failure> {
    match (flags.get("--phase"), flags.contains_key("--missing")) {
        (Some(phase), false) => phase
            .parse::<u32>()
            .map(PhaseSelector::Phase)
            .map_err(|_| Failure::usage(format!("--phase must be an integer: {phase}"))),
        (None, true) => Ok(PhaseSelector::Missing),
        _ => Err(Failure::usage(
            "test-plan requires exactly one of --phase N or --missing",
        )),
    }
}

fn bead_id(flags: &BTreeMap<String, String>) -> Result<String, Failure> {
    let id = required_name(flags, "--bead")?;
    let valid = !id.starts_with('.')
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(id)
    } else {
        Err(Failure::usage(format!("invalid bead id: {id}")))
    }
}
