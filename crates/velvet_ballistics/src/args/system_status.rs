#![forbid(unsafe_code)]
//! `system status` argument parsing: tokens, emit/profile/server options.

use std::ffi::OsString;

use super::error::ParseError;
use super::shared::{parse_output_format, strip_flag_value};
use super::types::{Command, DurabilityMode, SystemStatusOptions, VerifyProfile};

pub(super) fn parse_system(args: &[OsString]) -> Result<Command, ParseError> {
    let raw = args
        .get(2)
        .ok_or(ParseError::MissingArgument("system subcommand"))?;
    let subcommand = raw.to_str().ok_or_else(|| {
        ParseError::InvalidSystemStatusArgument("argument is not valid UTF-8".into())
    })?;
    match subcommand {
        "status" => parse_system_status_tokens(args.get(3..).ok_or(ParseError::NoCommand)?),
        other => Err(ParseError::InvalidSystemStatusArgument(format!(
            "unknown system command {other}"
        ))),
    }
}

fn parse_system_status_tokens(tokens: &[OsString]) -> Result<Command, ParseError> {
    let options = parse_system_status_options(tokens, SystemStatusOptions::default())?;
    let output = parse_output_format(tokens);
    Ok(Command::SystemStatus { options, output })
}

fn parse_system_status_options(
    mut args: &[OsString],
    mut options: SystemStatusOptions,
) -> Result<SystemStatusOptions, ParseError> {
    let mut seen_emit = false;
    let mut seen_profile = false;
    let mut seen_server = false;
    while let Some((flag, rest)) = args.split_first() {
        match flag.to_str() {
            Some("--json" | "--jsonl") => {
                args = rest;
            }
            Some("--emit") => {
                if seen_emit {
                    return Err(ParseError::InvalidSystemStatusArgument(
                        "duplicate flag: --emit".into(),
                    ));
                }
                seen_emit = true;
                let (updated, remaining) = parse_system_status_emit(rest, options)?;
                options = updated;
                args = remaining;
            }
            Some("--profile") => {
                if seen_profile {
                    return Err(ParseError::InvalidSystemStatusArgument(
                        "duplicate flag: --profile".into(),
                    ));
                }
                seen_profile = true;
                let (updated, remaining) = parse_system_status_profile(rest, options)?;
                options = updated;
                args = remaining;
            }
            Some("--server") => {
                if seen_server {
                    return Err(ParseError::InvalidSystemStatusArgument(
                        "duplicate flag: --server".into(),
                    ));
                }
                seen_server = true;
                let (updated, remaining) = parse_system_status_server(rest, options)?;
                options = updated;
                args = remaining;
            }
            Some(other) if other.starts_with('-') => {
                let flag_name = strip_flag_value(other);
                return Err(ParseError::InvalidSystemStatusArgument(format!(
                    "unknown flag {flag_name}"
                )));
            }
            Some(other) => {
                return Err(ParseError::InvalidSystemStatusArgument(format!(
                    "unexpected positional argument {other}"
                )));
            }
            None => {
                return Err(ParseError::InvalidSystemStatusArgument(
                    "argument is not valid UTF-8".into(),
                ));
            }
        }
    }
    Ok(options)
}

fn parse_system_status_emit(
    args: &[OsString],
    options: SystemStatusOptions,
) -> Result<(SystemStatusOptions, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, remaining)) => match raw.to_str() {
            Some("yaml") => Ok((
                SystemStatusOptions {
                    emit_yaml: true,
                    ..options
                },
                remaining,
            )),
            Some("text") => Ok((options, remaining)),
            Some(value) if value.starts_with("--") => Err(ParseError::MissingArgument("--emit")),
            Some(other) => Err(ParseError::InvalidSystemStatusArgument(format!(
                "unknown emit mode {other}"
            ))),
            None => Err(ParseError::InvalidSystemStatusArgument(
                "emit mode is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingArgument("--emit")),
    }
}

fn parse_system_status_profile(
    args: &[OsString],
    options: SystemStatusOptions,
) -> Result<(SystemStatusOptions, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, remaining)) => match raw.to_str() {
            Some("quick") => Ok((
                SystemStatusOptions {
                    profile: VerifyProfile::Quick,
                    ..options
                },
                remaining,
            )),
            Some("standard") => Ok((options, remaining)),
            Some("full") => Ok((
                SystemStatusOptions {
                    profile: VerifyProfile::Full,
                    ..options
                },
                remaining,
            )),
            Some(value) if value.starts_with("--") => Err(ParseError::MissingArgument("--profile")),
            Some(other) => Err(ParseError::UnknownProfile(other.into())),
            None => Err(ParseError::InvalidSystemStatusArgument(
                "profile is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingArgument("--profile")),
    }
}

fn parse_system_status_server(
    args: &[OsString],
    options: SystemStatusOptions,
) -> Result<(SystemStatusOptions, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, remaining)) => match raw.to_str() {
            Some(value) if value.starts_with("--") => Err(ParseError::MissingArgument("--server")),
            Some(value) => parse_server_mode(value)
                .map(|server| (SystemStatusOptions { server, ..options }, remaining)),
            None => Err(ParseError::InvalidSystemStatusArgument(
                "server mode is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingArgument("--server")),
    }
}

fn parse_server_mode(raw: &str) -> Result<DurabilityMode, ParseError> {
    match raw {
        "none" => Ok(DurabilityMode::None),
        other => Err(ParseError::UnknownServerMode(other.into())),
    }
}
