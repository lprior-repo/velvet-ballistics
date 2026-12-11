#![forbid(unsafe_code)]
//! Known-flag validation for subcommand argument lists: per-command
//! positional limits, value-flag shape checks, and emit-mode domains.

use std::ffi::OsString;

use super::error::ParseError;
use super::flag_spec::{FlagSpec, known_flag_spec};

/// Maximum positional arguments accepted per command, when the command's
/// parser is positional-countable. Commands with bespoke parsers return None.
fn max_positionals(command: &str) -> Option<usize> {
    match command {
        "validate" | "verify" | "explain" | "compile" | "bench-run" | "graph" | "simulate"
        | "run" | "run-compiled" | "submit" | "inspect" | "events" | "replay" | "resume"
        | "incident" | "retry" | "trace" | "cancel" | "answer" | "ai-context" => Some(1),
        "diff" => Some(2),
        "ipc-serve" | "doctor" => Some(0),
        _ => None,
    }
}

/// Value flags whose value is a filesystem path and must not be empty.
const PATH_VALUE_FLAGS: &[&str] = &[
    "--db",
    "--against",
    "--out",
    "--input-bin",
    "--socket",
    "--value",
    "--step-input",
];

pub(super) fn validate_known_flags(
    args: &[OsString],
    command: &'static str,
) -> Result<(), ParseError> {
    let mut index = 2_usize;
    let mut seen_value_flags: Vec<&str> = Vec::new();
    let mut positionals = 0_usize;
    let mut after_double_dash = false;
    while index < args.len() {
        let raw = args.get(index).ok_or_else(argument_index_overflow)?;
        let token = raw
            .to_str()
            .ok_or_else(|| ParseError::InvalidArgument("invalid UTF-8 argument".into()))?;
        if token.contains('\0') {
            return Err(ParseError::InvalidArgument(
                "argument contains NUL byte".into(),
            ));
        }
        if !after_double_dash && token == "--" {
            after_double_dash = true;
            index = advance_arg_index(index, 1_usize)?;
            continue;
        }
        if !after_double_dash && token.starts_with('-') {
            let (flag_name, attached) = match token.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (token, None),
            };
            let spec =
                known_flag_spec(command, flag_name).ok_or_else(|| ParseError::UnknownFlag {
                    command,
                    flag: flag_name.into(),
                })?;
            if let FlagSpec::Value(name) = spec {
                if seen_value_flags.contains(&name) {
                    return Err(ParseError::InvalidArgument(format!(
                        "duplicate flag: {name}"
                    )));
                }
                seen_value_flags.push(name);
                if let Some(value) = attached {
                    if attached_value_invalid(name, value) {
                        return Err(invalid_flag_value(command, name, value));
                    }
                    validate_flag_value_domain(command, name, value)?;
                    index = advance_arg_index(index, 1_usize)?;
                    continue;
                }
            } else if attached.is_some() {
                return Err(ParseError::InvalidArgument(format!(
                    "flag {flag_name} does not take a value"
                )));
            }
            index = validate_flag_value(args, index, command, spec)?;
        } else {
            if token.is_empty() {
                return Err(ParseError::InvalidArgument(
                    "empty positional argument".into(),
                ));
            }
            positionals = positionals
                .checked_add(1)
                .ok_or_else(argument_index_overflow)?;
            if let Some(max) = max_positionals(command)
                && positionals > max
            {
                return Err(ParseError::InvalidArgument(format!(
                    "unexpected argument: {token}"
                )));
            }
            index = advance_arg_index(index, 1_usize)?;
        }
    }
    Ok(())
}

fn attached_value_invalid(name: &str, value: &str) -> bool {
    value.is_empty() && PATH_VALUE_FLAGS.contains(&name)
}

fn invalid_flag_value(command: &str, name: &str, value: &str) -> ParseError {
    let _ = command;
    ParseError::InvalidArgument(format!(
        "empty value for {name}: a non-empty value is required (got {value:?})"
    ))
}

fn validate_flag_value(
    args: &[OsString],
    index: usize,
    command: &'static str,
    spec: FlagSpec,
) -> Result<usize, ParseError> {
    match spec {
        FlagSpec::Switch => advance_arg_index(index, 1_usize),
        FlagSpec::Value(name) => {
            let value_index = advance_arg_index(index, 1_usize)?;
            let raw = args
                .get(value_index)
                .ok_or(ParseError::MissingArgument(name))?;
            let value = raw
                .to_str()
                .ok_or_else(|| ParseError::InvalidArgument("invalid UTF-8 argument".into()))?;
            if value.contains('\0') {
                return Err(ParseError::InvalidArgument(
                    "argument contains NUL byte".into(),
                ));
            }
            if value.starts_with("--") {
                return Err(ParseError::MissingArgument(name));
            }
            if value.is_empty() && PATH_VALUE_FLAGS.contains(&name) {
                return Err(invalid_flag_value(command, name, value));
            }
            validate_flag_value_domain(command, name, value)?;
            advance_arg_index(index, 2_usize)
        }
    }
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

fn advance_arg_index(index: usize, amount: usize) -> Result<usize, ParseError> {
    index
        .checked_add(amount)
        .ok_or_else(argument_index_overflow)
}

fn argument_index_overflow() -> ParseError {
    ParseError::InvalidArgument("argument index overflow".into())
}
