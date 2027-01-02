#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlagSpec {
    Switch,
    Value(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActionListParseState {
    pub(crate) output: super::OutputFormat,
    pub(crate) registry: super::ActionRegistryMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActionInspectParseState {
    pub(crate) output: super::OutputFormat,
    pub(crate) registry: super::ActionRegistryMode,
}

pub(crate) fn known_flag_spec(command: &str, token: &str) -> Option<FlagSpec> {
    match command {
        "validate" | "explain" | "bench-run" | "graph" | "simulate" => output_flag_spec(token),
        "ai-context" => switch_flag_spec(token, "--json")
            .or_else(|| output_flag_spec(token))
            .or_else(|| value_flag_spec(token, "--db")),
        "inspect" | "replay" | "resume" | "incident" => {
            output_flag_spec(token).or_else(|| value_flag_spec(token, "--db"))
        }
        "retry" => output_flag_spec(token)
            .or_else(|| value_flag_spec(token, "--db"))
            .or_else(|| value_flag_spec(token, "--step"))
            .or_else(|| switch_flag_spec(token, "--from-start")),
        "verify" => output_flag_spec(token).or_else(|| value_flag_spec(token, "--profile")),
        "compile" => match token {
            "--emit" => Some(FlagSpec::Value("--emit")),
            "--out" => Some(FlagSpec::Value("--out")),
            _ => None,
        },
        "run" => output_flag_spec(token).or(match token {
            "--input-bin" => Some(FlagSpec::Value("--input-bin")),
            "--durability" => Some(FlagSpec::Value("--durability")),
            "--db" => Some(FlagSpec::Value("--db")),
            "--step" => Some(FlagSpec::Value("--step")),
            "--step-input" => Some(FlagSpec::Value("--step-input")),
            _ => None,
        }),
        "run-compiled" => output_flag_spec(token).or(match token {
            "--input-bin" => Some(FlagSpec::Value("--input-bin")),
            "--durability" => Some(FlagSpec::Value("--durability")),
            "--db" => Some(FlagSpec::Value("--db")),
            _ => None,
        }),
        "run-flow" => output_flag_spec(token).or(match token {
            "--contract" => Some(FlagSpec::Value("--contract")),
            "--input" => Some(FlagSpec::Value("--input")),
            "--db" => Some(FlagSpec::Value("--db")),
            _ => None,
        }),
        "ipc-serve" => match token {
            "--checkpoint-every-rows" => Some(FlagSpec::Value("--checkpoint-every-rows")),
            "--checkpoint-max-bytes" => Some(FlagSpec::Value("--checkpoint-max-bytes")),
            "--checkpoint-mode" => Some(FlagSpec::Value("--checkpoint-mode")),
            "--socket" => Some(FlagSpec::Value("--socket")),
            "--db" => Some(FlagSpec::Value("--db")),
            _ => None,
        },
        "events" => output_flag_spec(token).or(match token {
            "--db" => Some(FlagSpec::Value("--db")),
            "--status" => Some(FlagSpec::Value("--status")),
            "--limit" => Some(FlagSpec::Value("--limit")),
            _ => None,
        }),
        "trace" => output_flag_spec(token).or(match token {
            "--db" => Some(FlagSpec::Value("--db")),
            "--step" => Some(FlagSpec::Value("--step")),
            "--action" => Some(FlagSpec::Value("--action")),
            "--status" => Some(FlagSpec::Value("--status")),
            "--since-seq" => Some(FlagSpec::Value("--since-seq")),
            "--until-seq" => Some(FlagSpec::Value("--until-seq")),
            "--limit" => Some(FlagSpec::Value("--limit")),
            _ => None,
        }),
        "cancel" => output_flag_spec(token).or(match token {
            "--db" => Some(FlagSpec::Value("--db")),
            "--socket" => Some(FlagSpec::Value("--socket")),
            "--reason" => Some(FlagSpec::Value("--reason")),
            _ => None,
        }),
        "kill" => output_flag_spec(token).or(match token {
            "--db" => Some(FlagSpec::Value("--db")),
            _ => None,
        }),
        "doctor" => output_flag_spec(token).or_else(|| value_flag_spec(token, "--db")),
        "inspect-pending-ask" => output_flag_spec(token).or(match token {
            "--db" => Some(FlagSpec::Value("--db")),
            "--socket" => Some(FlagSpec::Value("--socket")),
            _ => None,
        }),
        "list-set-aside" => output_flag_spec(token)
            .or_else(|| value_flag_spec(token, "--db"))
            .or_else(|| value_flag_spec(token, "--limit")),
        "command-outcome" => output_flag_spec(token)
            .or_else(|| value_flag_spec(token, "--db"))
            .or_else(|| value_flag_spec(token, "--ticket")),
        "events-with-stats" => output_flag_spec(token)
            .or_else(|| value_flag_spec(token, "--db"))
            .or_else(|| value_flag_spec(token, "--from-sequence")),
        "answer" => output_flag_spec(token).or(match token {
            "--slot" => Some(FlagSpec::Value("--slot")),
            "--boundary-seq" => Some(FlagSpec::Value("--boundary-seq")),
            "--value" => Some(FlagSpec::Value("--value")),
            "--db" => Some(FlagSpec::Value("--db")),
            "--socket" => Some(FlagSpec::Value("--socket")),
            _ => None,
        }),
        "diff" => output_flag_spec(token).or(match token {
            "--db" => Some(FlagSpec::Value("--db")),
            "--against" => Some(FlagSpec::Value("--against")),
            _ => None,
        }),
        "submit" => output_flag_spec(token).or(match token {
            "--input-bin" => Some(FlagSpec::Value("--input-bin")),
            "--db" => Some(FlagSpec::Value("--db")),
            "--durability" => Some(FlagSpec::Value("--durability")),
            _ => None,
        }),
        _ => None,
    }
}

fn output_flag_spec(token: &str) -> Option<FlagSpec> {
    match token {
        "--emit" => Some(FlagSpec::Value("--emit")),
        _ => None,
    }
}

fn value_flag_spec(token: &str, flag: &'static str) -> Option<FlagSpec> {
    if token == flag {
        Some(FlagSpec::Value(flag))
    } else {
        None
    }
}

fn switch_flag_spec(token: &str, flag: &'static str) -> Option<FlagSpec> {
    if token == flag {
        Some(FlagSpec::Switch)
    } else {
        None
    }
}
