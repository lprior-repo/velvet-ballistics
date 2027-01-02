#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::PathBuf;

use super::error::ParseError;
pub(super) use super::flag_validation::validate_known_flags;
use super::types::OutputFormat;

pub(crate) fn parse_output_format(args: &[OsString]) -> OutputFormat {
    // Compile owns --emit for its file artifact, including on parse failure.
    if args.get(1).is_some_and(|command| command == "compile") {
        return OutputFormat::Text;
    }
    // On parse failure a malformed --emit may precede a valid one. Peek
    // rather than consume the next token: it may itself be an option.
    let mut tokens = args.iter().take_while(|arg| *arg != "--").peekable();
    while let Some(token) = tokens.next() {
        let value = if token == "--emit" {
            tokens.peek().and_then(|next| next.to_str())
        } else {
            token.to_str().and_then(|s| s.strip_prefix("--emit="))
        };
        if let Some(format) = value.and_then(output_mode) {
            return format;
        }
    }
    OutputFormat::Text
}

pub(super) fn output_mode(value: &str) -> Option<OutputFormat> {
    match value {
        "text" => Some(OutputFormat::Text),
        "yaml" => Some(OutputFormat::Yaml),
        "postcard" => Some(OutputFormat::Postcard),
        _ => None,
    }
}

pub(super) fn strip_flag_value(token: &str) -> &str {
    token.split_once('=').map_or(token, |(name, _)| name)
}

pub(super) fn validate_run_id(run_id: &str) -> Result<(), ParseError> {
    if run_id.is_empty() {
        return Err(ParseError::InvalidArgument("run_id is empty".into()));
    }
    if run_id.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ParseError::InvalidArgument(
            "run_id contains whitespace or control characters".into(),
        ));
    }
    Ok(())
}

pub(super) fn named_flag(args: &[OsString], flag: &str) -> Option<String> {
    for (i, arg) in args.iter().enumerate() {
        let Some(token) = arg.to_str() else {
            continue;
        };
        if token == "--" {
            break;
        }
        if token == flag {
            return args
                .get(i.checked_add(1)?)
                .and_then(|v| v.to_str())
                .map(String::from);
        }
        if let Some(value) = token
            .strip_prefix(flag)
            .and_then(|rest| rest.strip_prefix('='))
        {
            return Some(String::from(value));
        }
    }
    None
}

pub(super) fn has_flag(args: &[OsString], flag: &str) -> bool {
    args.iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == flag)
}

pub(super) fn find_positional(args: &[OsString], start_idx: usize) -> Option<PathBuf> {
    let command = args.get(1)?.to_str()?;
    let mut index = start_idx;
    while index < args.len() {
        let arg = args.get(index)?.to_str()?;
        if arg == "--" {
            return args.get(index.checked_add(1)?).map(PathBuf::from);
        }
        if arg.starts_with('-') {
            let (flag_name, attached) = match arg.split_once('=') {
                Some((name, _)) => (name, true),
                None => (arg, false),
            };
            let step = match super::flag_spec::known_flag_spec(command, flag_name) {
                Some(super::flag_spec::FlagSpec::Value(_)) if !attached => 2_usize,
                Some(super::flag_spec::FlagSpec::Switch | super::flag_spec::FlagSpec::Value(_))
                | None => 1_usize,
            };
            index = index.checked_add(step)?;
        } else {
            return Some(PathBuf::from(arg));
        }
    }
    None
}

pub(super) fn has_subcommand_help(args: &[OsString]) -> bool {
    match args.get(2..) {
        Some(rest) => rest
            .iter()
            .take_while(|arg| *arg != "--")
            .any(|arg| arg == "--help" || arg == "-h"),
        None => false,
    }
}

fn reject_legacy_json_flags(args: &[OsString]) -> Result<(), ParseError> {
    for arg in args.iter().skip(2).take_while(|arg| *arg != "--") {
        let Some(token) = arg.to_str() else {
            continue;
        };
        if token == "--json" || token == "--jsonl" {
            return Err(ParseError::InvalidArgument(
                "--json and --jsonl are unsupported; use --emit text|yaml|postcard".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn parse_args(args: &[OsString]) -> Result<super::types::Command, ParseError> {
    reject_legacy_json_flags(args)?;
    let raw_subcommand = args.get(1).ok_or(ParseError::NoCommand)?;
    let subcommand = raw_subcommand
        .to_str()
        .ok_or_else(|| ParseError::InvalidArgument("invalid UTF-8 argument".into()))?;

    use crate::command_registry::Verb;
    let canonical = match subcommand {
        "--help" | "-h" => "help",
        "--version" | "-V" => "version",
        other => other,
    };
    let (verb, _) = Verb::entries()
        .find(|(_, name)| *name == canonical)
        .ok_or_else(|| ParseError::UnknownCommand(subcommand.into()))?;
    match verb {
        Verb::Help => Ok(super::types::Command::Help { command: None }),
        Verb::Version => Ok(super::types::Command::Version),
        _ if has_subcommand_help(args) => Ok(super::types::Command::Help {
            command: Some(subcommand.into()),
        }),
        Verb::AgentContext => super::other::parse_agent_context(args),
        Verb::AiContext => super::other::parse_ai_context(args),
        Verb::Status => super::status::parse_status(args),
        Verb::System => super::system_status::parse_system(args),
        Verb::Action => super::action::parse_action(args),
        Verb::Validate => super::workflow::parse_validate(args),
        Verb::Verify => super::workflow::parse_verify(args),
        Verb::Explain => super::workflow::parse_explain(args),
        Verb::Compile => super::workflow::parse_compile(args),
        Verb::Run => super::workflow::parse_run(args),
        Verb::RunCompiled => super::workflow::parse_run_compiled(args),
        Verb::IpcServe => super::workflow::parse_ipc_serve(args),
        Verb::Inspect => super::run_ops::parse_inspect(args),
        Verb::Events => super::run_ops::parse_events(args),
        Verb::Replay => super::run_ops::parse_replay(args),
        Verb::Trace => super::trace::parse_trace(args),
        Verb::Retry => super::run_ops::parse_retry(args),
        Verb::Resume => super::run_ops::parse_resume(args),
        Verb::BenchRun => super::workflow::parse_bench_run(args),
        Verb::Doctor => super::other::parse_doctor(args),
        Verb::InspectPendingAsk => super::run_ops::parse_inspect_pending_ask(args),
        Verb::ListSetAside => super::run_ops::parse_list_set_aside(args),
        Verb::CommandOutcome => super::run_ops::parse_command_outcome(args),
        Verb::EventsWithStats => super::run_ops::parse_events_with_stats(args),
        Verb::Answer => super::run_ops::parse_answer(args),
        Verb::Graph => super::workflow::parse_graph(args),
        Verb::Diff => super::other::parse_diff(args),
        Verb::Incident => super::run_ops::parse_incident(args),
        Verb::Submit => super::workflow::parse_submit(args),
        Verb::Simulate => super::workflow::parse_simulate(args),
        Verb::Cancel => super::run_ops::parse_cancel(args),
        Verb::Kill => super::run_ops::parse_kill(args),
        Verb::RunFlow => super::workflow::parse_run_flow(args),
    }
}
