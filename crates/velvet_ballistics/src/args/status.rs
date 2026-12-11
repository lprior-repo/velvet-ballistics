//! Status command parsers.
#![forbid(unsafe_code)]

use std::ffi::OsString;

use super::error::ParseError;
use super::shared::{parse_output_format, strip_flag_value};
use super::status_value::{parse_status_u64_value, parse_status_usize_value};
use super::types::{Command, StatusOptions};

pub(super) fn parse_status(args: &[OsString]) -> Result<Command, ParseError> {
    let tokens = args.get(2..).ok_or(ParseError::NoCommand)?;
    let options = parse_status_options(tokens, StatusOptions::default())?;
    let output = parse_output_format(args);
    Ok(Command::Status { options, output })
}

/// Handle `--active-runs` for `parse_status_options`.
fn parse_status_active_runs(
    args: &[OsString],
    options: StatusOptions,
) -> Result<(StatusOptions, &[OsString]), ParseError> {
    if options.active_runs.is_some() {
        return Err(ParseError::InvalidStatusArgument(
            "duplicate flag: --active-runs".into(),
        ));
    }
    let parsed = parse_status_usize_value(args, "--active-runs")?;
    Ok((
        StatusOptions {
            active_runs: Some(parsed.value),
            ..options
        },
        parsed.remaining,
    ))
}

/// Handle `--queue-depth` for `parse_status_options`.
fn parse_status_queue_depth(
    args: &[OsString],
    options: StatusOptions,
) -> Result<(StatusOptions, &[OsString]), ParseError> {
    if options.queue_depth.is_some() {
        return Err(ParseError::InvalidStatusArgument(
            "duplicate flag: --queue-depth".into(),
        ));
    }
    let parsed = parse_status_usize_value(args, "--queue-depth")?;
    Ok((
        StatusOptions {
            queue_depth: Some(parsed.value),
            ..options
        },
        parsed.remaining,
    ))
}

/// Handle `--trace-dropped` for `parse_status_options`.
fn parse_status_trace_dropped(
    args: &[OsString],
    options: StatusOptions,
) -> Result<(StatusOptions, &[OsString]), ParseError> {
    if options.trace_dropped.is_some() {
        return Err(ParseError::InvalidStatusArgument(
            "duplicate flag: --trace-dropped".into(),
        ));
    }
    let parsed = parse_status_u64_value(args, "--trace-dropped")?;
    Ok((
        StatusOptions {
            trace_dropped: Some(parsed.value),
            ..options
        },
        parsed.remaining,
    ))
}

fn parse_status_options(
    mut args: &[OsString],
    mut options: StatusOptions,
) -> Result<StatusOptions, ParseError> {
    let mut seen_emit = false;
    loop {
        match args.split_first() {
            None => return validate_status_options(options),
            Some((flag, rest)) => match flag.to_str() {
                Some("--json" | "--jsonl") => {
                    args = rest;
                }
                Some("--emit") => {
                    if seen_emit {
                        return Err(ParseError::InvalidStatusArgument(
                            "duplicate flag: --emit".into(),
                        ));
                    }
                    seen_emit = true;
                    match rest.split_first() {
                        Some((emit, remaining)) => match emit.to_str() {
                            Some("yaml") => {
                                options = StatusOptions {
                                    emit_yaml: true,
                                    ..options
                                };
                                args = remaining;
                            }
                            Some("text") => {
                                args = remaining;
                            }
                            Some("postcard") => {
                                return Err(ParseError::InvalidStatusArgument(
                                    "postcard emit is not supported for status".into(),
                                ));
                            }
                            Some(value) if value.starts_with("--") => {
                                return Err(ParseError::MissingArgument("--emit"));
                            }
                            Some(other) => {
                                return Err(ParseError::InvalidStatusArgument(format!(
                                    "unknown emit mode {other}"
                                )));
                            }
                            None => {
                                return Err(ParseError::InvalidStatusArgument(
                                    "emit mode is not valid UTF-8".into(),
                                ));
                            }
                        },
                        None => {
                            return Err(ParseError::MissingArgument("--emit"));
                        }
                    }
                }
                Some("--active-runs") => {
                    let (updated, remaining) = parse_status_active_runs(rest, options)?;
                    options = updated;
                    args = remaining;
                }
                Some("--queue-depth") => {
                    let (updated, remaining) = parse_status_queue_depth(rest, options)?;
                    options = updated;
                    args = remaining;
                }
                Some("--trace-dropped") => {
                    let (updated, remaining) = parse_status_trace_dropped(rest, options)?;
                    options = updated;
                    args = remaining;
                }
                Some(other) if other.starts_with('-') => {
                    let flag_name = strip_flag_value(other);
                    return Err(ParseError::InvalidStatusArgument(format!(
                        "unknown flag {flag_name}"
                    )));
                }
                Some(other) => {
                    return Err(ParseError::InvalidStatusArgument(format!(
                        "unexpected positional argument {other}"
                    )));
                }
                None => {
                    return Err(ParseError::InvalidStatusArgument(
                        "argument is not valid UTF-8".into(),
                    ));
                }
            },
        }
    }
}

fn validate_status_options(options: StatusOptions) -> Result<StatusOptions, ParseError> {
    let config = vb_runtime::shard::ShardConfig::default();
    validate_status_usize_limit(
        options.queue_depth,
        config.command_queue_capacity,
        "--queue-depth",
    )?;
    validate_status_usize_limit(options.active_runs, config.max_active_runs, "--active-runs")?;
    Ok(options)
}

fn validate_status_usize_limit(
    value: Option<usize>,
    max: usize,
    flag: &'static str,
) -> Result<(), ParseError> {
    match value {
        Some(actual) if actual > max => Err(ParseError::InvalidStatusArgument(format!(
            "{flag} must be <= {max}"
        ))),
        Some(_) | None => Ok(()),
    }
}
