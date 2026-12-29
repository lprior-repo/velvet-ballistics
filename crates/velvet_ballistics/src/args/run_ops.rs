#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::PathBuf;

use super::answer_selector::AnswerSelector;
use super::error::ParseError;
use super::shared::{
    find_positional, has_flag, named_flag, parse_output_format, validate_known_flags,
    validate_run_id,
};
use super::types::{Command, EventStatus, OutputFormat};
use vb_core::ids::SlotIdx;

pub(super) struct RunDbArgs {
    pub(super) run_id: String,
    pub(super) db: PathBuf,
    pub(super) output: OutputFormat,
}

pub(super) fn parse_run_db_args(
    args: &[OsString],
    command: &'static str,
) -> Result<RunDbArgs, ParseError> {
    validate_known_flags(args, command)?;
    let run_id = find_positional(args, 2)
        .and_then(|path| path.to_str().map(String::from))
        .ok_or(ParseError::MissingArgument("run_id"))?;
    validate_run_id(&run_id)?;
    let db = named_flag(args, "--db").ok_or(ParseError::MissingArgument("--db"))?;
    let output = parse_output_format(args);
    Ok(RunDbArgs {
        run_id,
        db: PathBuf::from(db),
        output,
    })
}

pub(super) fn parse_inspect(args: &[OsString]) -> Result<Command, ParseError> {
    let a = parse_run_db_args(args, "inspect")?;
    Ok(Command::Inspect {
        run_id: a.run_id,
        db: a.db,
        output: a.output,
    })
}

pub(super) fn parse_events(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "events")?;
    let a = parse_run_db_args(args, "events")?;
    let status = match named_flag(args, "--status") {
        Some(raw) => Some(parse_event_status(&raw)?),
        None => None,
    };
    let limit = match named_flag(args, "--limit") {
        Some(raw) => Some(parse_event_limit(&raw)?),
        None => None,
    };
    Ok(Command::Events {
        run_id: a.run_id,
        db: a.db,
        output: a.output,
        status,
        limit,
    })
}

fn parse_event_status(raw: &str) -> Result<EventStatus, ParseError> {
    match raw {
        "pending" => Ok(EventStatus::Pending),
        "active" => Ok(EventStatus::Active),
        "waiting_answer" => Ok(EventStatus::WaitingAnswer),
        "cancelled" => Ok(EventStatus::Cancelled),
        "completed" => Ok(EventStatus::Completed),
        "failed" => Ok(EventStatus::Failed),
        other => Err(ParseError::UnknownEventStatus(other.into())),
    }
}

fn parse_event_limit(raw: &str) -> Result<i64, ParseError> {
    let value = raw
        .parse::<i64>()
        .map_err(|_| ParseError::InvalidStatusArgument("--limit must be an integer".into()))?;
    if value < 0 {
        return Err(ParseError::InvalidStatusArgument(
            "--limit must be non-negative".into(),
        ));
    }
    Ok(value)
}

pub(super) fn parse_replay(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "replay")?;
    let a = parse_run_db_args(args, "replay")?;
    Ok(Command::Replay {
        run_id: a.run_id,
        db: a.db,
        output: a.output,
    })
}

pub(super) fn parse_retry(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "retry")?;
    let a = parse_run_db_args(args, "retry")?;
    let step_raw = named_flag(args, "--step").ok_or(ParseError::MissingArgument("--step"))?;
    let step = step_raw
        .parse::<u16>()
        .map_err(|_| ParseError::InvalidStep(step_raw))?;
    Ok(Command::Retry {
        run_id: a.run_id,
        step,
        db: a.db,
        output: a.output,
        from_start: has_flag(args, "--from-start"),
    })
}

pub(super) fn parse_resume(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "resume")?;
    let a = parse_run_db_args(args, "resume")?;
    Ok(Command::Resume {
        run_id: a.run_id,
        db: a.db,
        output: a.output,
    })
}

pub(super) fn parse_cancel(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "cancel")?;
    let run_id = find_positional(args, 2)
        .and_then(|path| path.to_str().map(String::from))
        .ok_or(ParseError::MissingArgument("run_id"))?;
    validate_run_id(&run_id)?;
    let db = named_flag(args, "--db").ok_or(ParseError::MissingArgument("--db"))?;
    let reason = named_flag(args, "--reason");
    if reason.as_ref().is_some_and(|r| r.len() > 256) {
        return Err(ParseError::ReasonTooLong);
    }
    let output = parse_output_format(args);
    Ok(Command::Cancel {
        run_id,
        db: PathBuf::from(db),
        socket: named_flag(args, "--socket").map(PathBuf::from),
        reason,
        output,
    })
}

pub(super) fn parse_kill(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "kill")?;
    let run_id = find_positional(args, 2)
        .and_then(|path| path.to_str().map(String::from))
        .ok_or(ParseError::MissingArgument("run_id"))?;
    validate_run_id(&run_id)?;
    let db = named_flag(args, "--db").ok_or(ParseError::MissingArgument("--db"))?;
    let output = parse_output_format(args);
    Ok(Command::Kill {
        run_id,
        db: PathBuf::from(db),
        output,
    })
}

pub(super) fn parse_incident(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "incident")?;
    let a = parse_run_db_args(args, "incident")?;
    Ok(Command::Incident {
        run_id: a.run_id,
        db: a.db,
        output: a.output,
    })
}

pub(super) fn parse_inspect_pending_ask(args: &[OsString]) -> Result<Command, ParseError> {
    let a = parse_run_db_args(args, "inspect-pending-ask")?;
    Ok(Command::InspectPendingAsk {
        run_id: a.run_id,
        db: a.db,
        socket: named_flag(args, "--socket").map(PathBuf::from),
        output: a.output,
    })
}

fn parse_u64_flag(args: &[OsString], flag: &'static str) -> Result<u64, ParseError> {
    let raw = named_flag(args, flag).ok_or(ParseError::MissingArgument(flag))?;
    raw.parse::<u64>()
        .map_err(|_| ParseError::InvalidArgument(format!("{flag} must be an unsigned integer")))
}

pub(super) fn parse_list_set_aside(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "list-set-aside")?;
    let db = named_flag(args, "--db").ok_or(ParseError::MissingArgument("--db"))?;
    let from_run = find_positional(args, 2)
        .and_then(|path| path.to_str().map(String::from))
        .ok_or(ParseError::MissingArgument("run_id"))?;
    validate_run_id(&from_run)?;
    let limit = named_flag(args, "--limit")
        .map(|value| {
            value.parse::<u32>().map_err(|_| {
                ParseError::InvalidArgument("--limit must be an unsigned integer".into())
            })
        })
        .transpose()?
        .unwrap_or(256);
    Ok(Command::ListSetAside {
        from_run,
        limit,
        db: PathBuf::from(db),
        output: parse_output_format(args),
    })
}

pub(super) fn parse_command_outcome(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "command-outcome")?;
    let a = parse_run_db_args(args, "command-outcome")?;
    let ticket = parse_u64_flag(args, "--ticket")?;
    Ok(Command::QueryCommandOutcome {
        run_id: a.run_id,
        ticket,
        db: a.db,
        output: a.output,
    })
}

pub(super) fn parse_events_with_stats(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "events-with-stats")?;
    let a = parse_run_db_args(args, "events-with-stats")?;
    let from_sequence = named_flag(args, "--from-sequence")
        .map(|value| {
            value.parse::<u64>().map_err(|_| {
                ParseError::InvalidArgument("--from-sequence must be an unsigned integer".into())
            })
        })
        .transpose()?
        .unwrap_or(0);
    Ok(Command::EventsWithStats {
        run_id: a.run_id,
        from_sequence,
        db: a.db,
        output: a.output,
    })
}

pub(super) fn parse_answer(args: &[OsString]) -> Result<Command, ParseError> {
    validate_known_flags(args, "answer")?;
    let run_id = run_id_argument(args)?;
    let (selector, value_file) = answer_selector_and_file(args)?;
    let db = required_flag(args, "--db")?;
    let socket = named_flag(args, "--socket").map(PathBuf::from);
    let output = parse_output_format(args);
    Ok(Command::Answer {
        run_id,
        selector,
        value_file: PathBuf::from(value_file),
        db: PathBuf::from(db),
        socket,
        output,
    })
}

fn run_id_argument(args: &[OsString]) -> Result<String, ParseError> {
    let run_id = find_positional(args, 2)
        .and_then(|path| path.to_str().map(String::from))
        .ok_or(ParseError::MissingArgument("run_id"))?;
    validate_run_id(&run_id)?;
    Ok(run_id)
}

fn answer_selector_and_file(args: &[OsString]) -> Result<(AnswerSelector, String), ParseError> {
    let slot = parse_answer_slot(required_flag(args, "--slot")?)?;
    let raw_seq = required_flag(args, "--boundary-seq")?;
    let boundary_seq = raw_seq
        .parse::<u64>()
        .map_err(|_| ParseError::InvalidArgument(format!("invalid --boundary-seq: {raw_seq}")))?;
    Ok((
        AnswerSelector { slot, boundary_seq },
        required_flag(args, "--value")?,
    ))
}

fn parse_answer_slot(raw: String) -> Result<SlotIdx, ParseError> {
    raw.parse::<u16>()
        .map(SlotIdx::new)
        .map_err(|_| ParseError::InvalidArgument(format!("invalid --slot: {raw}")))
}

fn required_flag(args: &[OsString], flag: &'static str) -> Result<String, ParseError> {
    named_flag(args, flag).ok_or(ParseError::MissingArgument(flag))
}
