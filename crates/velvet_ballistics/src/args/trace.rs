//! Trace command parser.
#![forbid(unsafe_code)]

use std::ffi::OsString;

use crate::commands_journal::{TraceFilters, TraceStatus};

use super::error::ParseError;
use super::run_ops::parse_run_db_args;
use super::shared::named_flag;
use super::types::Command;

pub(super) fn parse_trace(args: &[OsString]) -> Result<Command, ParseError> {
    validate_trace_args(args)?;
    let a = parse_run_db_args(args, "trace")?;
    let filters = parse_trace_filters(args)?;
    Ok(Command::Trace {
        run_id: a.run_id,
        db: a.db,
        output: a.output,
        filters,
    })
}

fn canonical_trace_value_flag(flag: &str) -> Option<&'static str> {
    match flag {
        "--db" => Some("--db"),
        "--step" => Some("--step"),
        "--action" => Some("--action"),
        "--status" => Some("--status"),
        "--since-seq" => Some("--since-seq"),
        "--until-seq" => Some("--until-seq"),
        "--limit" => Some("--limit"),
        "--emit" => Some("--emit"),
        _ => None,
    }
}

fn validate_trace_args(args: &[OsString]) -> Result<(), ParseError> {
    let mut index = 2_usize;
    let mut positionals = 0_usize;
    let mut after_double_dash = false;
    while index < args.len() {
        let Some(raw) = args.get(index).and_then(|arg| arg.to_str()) else {
            return Err(ParseError::InvalidTraceArgument(
                "argument is not valid UTF-8".into(),
            ));
        };
        if raw.contains('\0') {
            return Err(ParseError::InvalidTraceArgument(
                "argument contains NUL byte".into(),
            ));
        }
        if !after_double_dash && raw == "--" {
            after_double_dash = true;
            index = index.saturating_add(1);
            continue;
        }
        if !after_double_dash && raw.starts_with('-') {
            let (flag_name, attached) = match raw.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (raw, None),
            };
            if matches!(flag_name, "--json" | "--jsonl") {
                if attached.is_some() {
                    return Err(ParseError::InvalidTraceArgument(format!(
                        "flag {flag_name} does not take a value"
                    )));
                }
                index = index.saturating_add(1);
                continue;
            }
            if let Some(canonical) = canonical_trace_value_flag(flag_name) {
                if let Some(value) = attached {
                    if canonical == "--emit" {
                        validate_flag_value_domain("trace", "--emit", value)?;
                    }
                    index = index.saturating_add(1);
                    continue;
                }
                let Some(raw_value) = args.get(index.saturating_add(1)) else {
                    return Err(ParseError::MissingArgument(canonical));
                };
                let Some(value) = raw_value.to_str() else {
                    return Err(ParseError::InvalidTraceArgument(
                        "argument is not valid UTF-8".into(),
                    ));
                };
                if value.contains('\0') {
                    return Err(ParseError::InvalidTraceArgument(
                        "argument contains NUL byte".into(),
                    ));
                }
                if value.starts_with("--") {
                    return Err(ParseError::MissingArgument(canonical));
                }
                if canonical == "--emit" {
                    validate_flag_value_domain("trace", "--emit", value)?;
                }
                index = index.saturating_add(2);
                continue;
            }
            return Err(ParseError::InvalidTraceArgument(format!(
                "unknown trace flag: {flag_name}"
            )));
        }
        positionals = positionals.saturating_add(1);
        if positionals > 1 {
            return Err(ParseError::InvalidTraceArgument(format!(
                "unexpected positional argument: {raw}"
            )));
        }
        index = index.saturating_add(1);
    }
    Ok(())
}

fn validate_flag_value_domain(
    command: &'static str,
    name: &'static str,
    value: &str,
) -> Result<(), ParseError> {
    if name != "--emit" {
        return Ok(());
    }
    if command == "compile" {
        return Ok(());
    }
    let valid = matches!(value, "text" | "yaml" | "postcard");
    if valid {
        Ok(())
    } else {
        Err(ParseError::InvalidArgument(format!(
            "unknown emit mode for {command}: {value}"
        )))
    }
}

fn parse_trace_filters(args: &[OsString]) -> Result<TraceFilters, ParseError> {
    let step = match named_flag(args, "--step") {
        Some(raw) => Some(parse_trace_u16("--step", &raw)?),
        None => None,
    };
    let action = match named_flag(args, "--action") {
        Some(raw) => Some(parse_trace_u16("--action", &raw)?),
        None => None,
    };
    let status = match named_flag(args, "--status") {
        Some(raw) => Some(parse_trace_status(&raw)?),
        None => None,
    };
    let since_seq = match named_flag(args, "--since-seq") {
        Some(raw) => Some(parse_trace_u64("--since-seq", &raw)?),
        None => None,
    };
    let until_seq = match named_flag(args, "--until-seq") {
        Some(raw) => Some(parse_trace_u64("--until-seq", &raw)?),
        None => None,
    };
    let limit = match named_flag(args, "--limit") {
        Some(raw) => Some(parse_trace_limit(&raw)?),
        None => None,
    };

    Ok(TraceFilters {
        step,
        action,
        status,
        since_seq,
        until_seq,
        limit,
    })
}

fn parse_trace_u16(flag: &'static str, raw: &str) -> Result<u16, ParseError> {
    raw.parse::<u16>()
        .map_err(|_| ParseError::InvalidTraceArgument(format!("{flag} must be a valid u16")))
}

fn parse_trace_limit(raw: &str) -> Result<usize, ParseError> {
    raw.parse::<usize>()
        .map_err(|_| ParseError::InvalidTraceArgument("--limit must be a valid usize".into()))
}

fn parse_trace_u64(flag: &'static str, raw: &str) -> Result<u64, ParseError> {
    raw.parse::<u64>()
        .map_err(|_| ParseError::InvalidTraceArgument(format!("{flag} must be a valid u64")))
}

fn parse_trace_status(raw: &str) -> Result<TraceStatus, ParseError> {
    match raw {
        "pending" => Ok(TraceStatus::Pending),
        "active" => Ok(TraceStatus::Active),
        "waiting_answer" => Ok(TraceStatus::WaitingAnswer),
        "cancelled" => Ok(TraceStatus::Cancelled),
        "completed" => Ok(TraceStatus::Completed),
        "failed" => Ok(TraceStatus::Failed),
        other => Err(ParseError::UnknownEventStatus(other.into())),
    }
}
