//! Action command parsers.
#![forbid(unsafe_code)]

use std::ffi::OsString;

use super::error::ParseError;
use super::flag_spec::{ActionInspectParseState, ActionListParseState};
use super::shared::strip_flag_value;
use super::types::{ActionRegistryMode, Command, OutputFormat};

pub(super) fn parse_action(args: &[OsString]) -> Result<Command, ParseError> {
    let raw_command = args
        .get(2)
        .ok_or(ParseError::MissingArgument("action subcommand"))?;
    let action_command = raw_command
        .to_str()
        .ok_or_else(|| ParseError::InvalidArgument("invalid UTF-8 argument".into()))?;
    let action_args = match args.get(3..) {
        Some(values) => values,
        None => &[],
    };
    if action_command == "inspect" {
        return parse_action_inspect(action_args);
    }
    if action_command != "list" {
        return Err(ParseError::UnknownActionCommand(action_command.into()));
    }
    let parsed = parse_action_list_args(
        action_args,
        ActionListParseState {
            output: OutputFormat::Text,
            registry: ActionRegistryMode::Registered,
        },
    )?;
    Ok(Command::ActionList {
        output: parsed.output,
        registry: parsed.registry,
    })
}

fn parse_action_inspect(args: &[OsString]) -> Result<Command, ParseError> {
    let (raw_name, rest, after_double_dash) = match args.split_first() {
        Some((first, tail)) if first == "--" => {
            let (name, remaining) = tail
                .split_first()
                .ok_or(ParseError::MissingArgument("action_name"))?;
            (name, remaining, true)
        }
        Some((first, tail)) => (first, tail, false),
        None => return Err(ParseError::MissingArgument("action_name")),
    };
    let raw_str = raw_name
        .to_str()
        .ok_or_else(|| ParseError::InvalidActionName(format!("{raw_name:?}")))?;
    if !after_double_dash && raw_str.starts_with('-') {
        return Err(ParseError::MissingArgument("action_name"));
    }
    let action_name = raw_str.trim().to_string();
    // `action list` shows numeric IDs; accept them for inspect too.
    let action_name = match action_name.parse::<u16>() {
        Ok(id) => match crate::action_specs::action_name_for_id(id) {
            Some(name) => name.to_string(),
            None => action_name,
        },
        Err(_) => action_name,
    };
    if action_name.is_empty() {
        return Err(ParseError::InvalidActionName("action name is empty".into()));
    }
    if action_name.len() > 64 {
        return Err(ParseError::InvalidActionName(
            "action name exceeds maximum length of 64 characters".into(),
        ));
    }
    if action_name.chars().any(|c| c.is_whitespace()) {
        return Err(ParseError::InvalidActionName(
            "action name contains whitespace".into(),
        ));
    }
    if action_name.chars().any(char::is_control) {
        return Err(ParseError::InvalidActionName(
            "action name contains control characters".into(),
        ));
    }
    let parsed = parse_action_inspect_args(
        rest,
        ActionInspectParseState {
            output: OutputFormat::Text,
            registry: ActionRegistryMode::Registered,
        },
    )?;
    Ok(Command::ActionInspect {
        action_name,
        output: parsed.output,
        registry: parsed.registry,
    })
}

fn parse_action_inspect_args(
    mut args: &[OsString],
    mut state: ActionInspectParseState,
) -> Result<ActionInspectParseState, ParseError> {
    let mut seen_emit = false;
    let mut seen_registry = false;
    while let Some((raw, rest)) = args.split_first() {
        match raw.to_str() {
            Some("--emit") => {
                if seen_emit {
                    return Err(ParseError::InvalidActionInspectArgument(
                        "duplicate flag: --emit".into(),
                    ));
                }
                seen_emit = true;
                let (updated, remaining) = parse_action_inspect_emit(rest, state)?;
                state = updated;
                args = remaining;
            }
            Some("--registry") => {
                if seen_registry {
                    return Err(ParseError::InvalidActionInspectArgument(
                        "duplicate flag: --registry".into(),
                    ));
                }
                seen_registry = true;
                let (updated, remaining) = parse_action_inspect_registry_arg(rest, state)?;
                state = updated;
                args = remaining;
            }
            Some(flag) if flag.starts_with('-') => {
                let flag_name = strip_flag_value(flag);
                return Err(ParseError::UnknownActionInspectFlag(flag_name.into()));
            }
            Some(arg) => {
                return Err(ParseError::UnexpectedActionInspectArgument(arg.into()));
            }
            None => {
                return Err(ParseError::UnexpectedActionInspectArgument(format!(
                    "{raw:?}"
                )));
            }
        }
    }
    Ok(state)
}

fn parse_action_inspect_emit(
    args: &[OsString],
    state: ActionInspectParseState,
) -> Result<(ActionInspectParseState, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, rest)) => match raw.to_str() {
            Some("yaml") => Ok((
                ActionInspectParseState {
                    output: OutputFormat::Yaml,
                    ..state
                },
                rest,
            )),
            Some("postcard") => Ok((
                ActionInspectParseState {
                    output: OutputFormat::Postcard,
                    ..state
                },
                rest,
            )),
            Some("text") => Ok((state, rest)),
            Some(value) if value.starts_with("--") => Err(ParseError::MissingArgument("--emit")),
            Some(value) => Err(ParseError::InvalidActionInspectArgument(format!(
                "unknown emit mode {value}"
            ))),
            None => Err(ParseError::InvalidActionInspectArgument(
                "emit mode is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingArgument("--emit")),
    }
}

fn parse_action_list_args(
    mut args: &[OsString],
    mut state: ActionListParseState,
) -> Result<ActionListParseState, ParseError> {
    let mut seen_emit = false;
    let mut seen_registry = false;
    while let Some((raw, rest)) = args.split_first() {
        match raw.to_str() {
            Some("--emit") => {
                if seen_emit {
                    return Err(ParseError::InvalidActionListArgument(
                        "duplicate flag: --emit".into(),
                    ));
                }
                seen_emit = true;
                let (updated, remaining) = parse_action_list_emit(rest, state)?;
                state = updated;
                args = remaining;
            }
            Some("--registry") => {
                if seen_registry {
                    return Err(ParseError::InvalidActionListArgument(
                        "duplicate flag: --registry".into(),
                    ));
                }
                seen_registry = true;
                let (updated, remaining) = parse_action_registry_arg(rest, state)?;
                state = updated;
                args = remaining;
            }
            Some(flag) if flag.starts_with('-') => {
                let flag_name = strip_flag_value(flag);
                return Err(ParseError::UnknownActionListFlag(flag_name.into()));
            }
            Some(arg) => {
                return Err(ParseError::UnexpectedActionListArgument(arg.into()));
            }
            None => {
                return Err(ParseError::UnexpectedActionListArgument(format!("{raw:?}")));
            }
        }
    }
    Ok(state)
}

fn parse_action_list_emit(
    args: &[OsString],
    state: ActionListParseState,
) -> Result<(ActionListParseState, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, rest)) => match raw.to_str() {
            Some("yaml") => Ok((
                ActionListParseState {
                    output: OutputFormat::Yaml,
                    ..state
                },
                rest,
            )),
            Some("postcard") => Ok((
                ActionListParseState {
                    output: OutputFormat::Postcard,
                    ..state
                },
                rest,
            )),
            Some("text") => Ok((state, rest)),
            Some(value) if value.starts_with("--") => Err(ParseError::MissingArgument("--emit")),
            Some(value) => Err(ParseError::InvalidActionListArgument(format!(
                "unknown emit mode {value}"
            ))),
            None => Err(ParseError::InvalidActionListArgument(
                "emit mode is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingArgument("--emit")),
    }
}

fn parse_action_registry_arg(
    args: &[OsString],
    state: ActionListParseState,
) -> Result<(ActionListParseState, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, rest)) => match raw.to_str() {
            Some(value) if value.starts_with("--") => Err(ParseError::MissingActionRegistryValue),
            Some(value) => parse_action_registry_mode(value)
                .map(|registry| (ActionListParseState { registry, ..state }, rest)),
            None => Err(ParseError::InvalidActionListArgument(
                "registry mode is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingActionRegistryValue),
    }
}

fn parse_action_inspect_registry_arg(
    args: &[OsString],
    state: ActionInspectParseState,
) -> Result<(ActionInspectParseState, &[OsString]), ParseError> {
    match args.split_first() {
        Some((raw, rest)) => match raw.to_str() {
            Some(value) if value.starts_with("--") => Err(ParseError::MissingActionRegistryValue),
            Some(value) => parse_action_registry_mode(value)
                .map(|registry| (ActionInspectParseState { registry, ..state }, rest)),
            None => Err(ParseError::InvalidActionInspectArgument(
                "registry mode is not valid UTF-8".into(),
            )),
        },
        None => Err(ParseError::MissingActionRegistryValue),
    }
}

fn parse_action_registry_mode(value: &str) -> Result<ActionRegistryMode, ParseError> {
    match value {
        "registered" => Ok(ActionRegistryMode::Registered),
        "empty" => Ok(ActionRegistryMode::Empty),
        "uninitialized" => Ok(ActionRegistryMode::Uninitialized),
        other => Err(ParseError::UnknownActionRegistry(other.into())),
    }
}
