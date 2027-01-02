//! Command dispatch, stream behavior and artifact commit ordering.

use std::{io::Write, path::Path};

use super::{
    args::{Command, parse},
    counts,
    exit::Exit,
    files, findings,
    phases::{Failure, Outcome, Phases, Unavailable},
};

const USAGE: &str = "usage:\n  flow fmt FILE\n  flow contract CONTRACT\n  flow check FILE --contract CONTRACT\n  flow build FILE --contract CONTRACT --out ARTIFACT\n  flow verify ARTIFACT --contract CONTRACT\n  flow explain CODE\n";

/// Runs `flow` with the arguments after the program name and returns the exit code.
#[must_use]
pub fn run(args: &[String]) -> u8 {
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    run_with(args, &mut Unavailable, &mut stdout, &mut stderr)
}

fn run_with(
    args: &[String],
    phases: &mut dyn Phases,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let command = match parse(args) {
        Ok(command) => command,
        Err(()) => return message(stderr, USAGE.as_bytes(), Exit::Usage),
    };
    match execute(&command, phases) {
        Ok(outcome) => commit(&command, outcome, stdout, stderr),
        Err(failure) => refuse(&command, failure, stdout, stderr),
    }
}

fn execute(command: &Command, phases: &mut dyn Phases) -> Result<Outcome, Failure> {
    let (source_path, contract_path) = match command {
        Command::Fmt { file } => (file.as_str(), ""),
        Command::Contract { contract } => ("", contract.as_str()),
        Command::Check { file, contract } | Command::Build { file, contract, .. } => {
            (file.as_str(), contract.as_str())
        }
        Command::Verify { artifact, contract } => (artifact.as_str(), contract.as_str()),
        Command::Explain { .. } => ("", ""),
    };
    let source = input(source_path)?;
    let contract = input(contract_path)?;
    phases.execute(command, &source, &contract)
}

fn input(path: &str) -> Result<Vec<u8>, Failure> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    files::read(Path::new(path)).map_err(|_| Failure::input())
}

fn commit(
    command: &Command,
    outcome: Outcome,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    if let Command::Build { out, .. } = command
        && let Err(()) = write_build_artifact(out, &outcome.artifact)
    {
        return message(stderr, b"flow: cannot write artifact\n", Exit::NoVerdict);
    }
    let counting = matches!(command, Command::Check { .. } | Command::Build { .. });
    if counting != outcome.counts.is_some() {
        return message(
            stderr,
            b"flow: compiler phase returned invalid counts\n",
            Exit::NoVerdict,
        );
    }
    let mut output = outcome.stdout;
    if let Some(graphs) = outcome.counts {
        output.extend_from_slice(counts::render(&graphs).as_bytes());
    }
    if stdout.write_all(&output).is_err() || stdout.flush().is_err() {
        return Exit::NoVerdict.code();
    }
    Exit::Accepted.code()
}

fn write_build_artifact(path: &str, artifact: &Option<Vec<u8>>) -> Result<(), ()> {
    let Some(bytes) = artifact.as_deref() else {
        return Err(());
    };
    files::replace(Path::new(path), bytes).map_err(|_| ())
}

fn refuse(
    command: &Command,
    failure: Failure,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> u8 {
    let counting = matches!(command, Command::Check { .. } | Command::Build { .. });
    if failure.counts.is_some() && !counting {
        return message(
            stderr,
            b"flow: compiler phase returned invalid counts\n",
            Exit::NoVerdict,
        );
    }
    if failure.exit == Exit::Refused {
        let Some(rendered) = findings::render(&failure.findings) else {
            return message(
                stderr,
                b"flow: finding exceeds diagnostic limit\n",
                Exit::NoVerdict,
            );
        };
        if rendered.is_empty() {
            return message(stderr, b"flow: refusal has no findings\n", Exit::NoVerdict);
        }
        let mut output = rendered.into_bytes();
        if let Some(graphs) = failure.counts {
            output.extend_from_slice(counts::render(&graphs).as_bytes());
        }
        if stdout.write_all(&output).is_err() || stdout.flush().is_err() {
            return Exit::NoVerdict.code();
        }
        return Exit::Refused.code();
    }
    let text = if failure.exit == Exit::Input {
        b"flow: missing, unreadable or invalid input\n".as_slice()
    } else {
        b"flow: compiler phase unavailable; no verdict\n".as_slice()
    };
    message(stderr, text, failure.exit)
}

fn message(stderr: &mut dyn Write, text: &[u8], exit: Exit) -> u8 {
    if stderr.write_all(text).is_err() || stderr.flush().is_err() {
        Exit::NoVerdict.code()
    } else {
        exit.code()
    }
}

#[cfg(test)]
mod tests;
