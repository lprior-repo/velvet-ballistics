//! Pinned Z3 discovery and one-process-per-goal execution.

use sha2::{Digest, Sha256};
use std::env;
use std::fmt;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_SCRIPT_BYTES: u64 = 1_048_576;
const MAX_OUTPUT_BYTES: u64 = 65_536;
const MAX_BINARY_BYTES: u64 = 268_435_456;
const POLL_INTERVAL: Duration = Duration::from_millis(2);

/// The two answers which can have a certificate. Every other result is an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Sat,
    Unsat,
}

/// A solver answer and the resource count reported by that same process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub answer: Answer,
    pub rlimit_count: u64,
}

/// A discovered solver binary and its checker-identity metadata.
#[derive(Clone, Debug)]
pub struct Solver {
    path: PathBuf,
    version: String,
    binary_digest: [u8; 32],
}

/// Failure to discover, execute, or strictly interpret Z3. None is a verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SolverError {
    NotFound,
    Io(String),
    Version(String),
    OutputTooLarge,
    InvalidOutput,
    InvalidAnswer(String),
    Watchdog,
    Thread(String),
}

impl fmt::Display for SolverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("Z3 was not found on PATH"),
            Self::Io(message) => write!(f, "solver I/O failed: {message}"),
            Self::Version(message) => write!(f, "unexpected Z3 version: {message}"),
            Self::OutputTooLarge => f.write_str("solver output or input exceeded its bound"),
            Self::InvalidOutput => f.write_str("solver output was malformed"),
            Self::InvalidAnswer(answer) => write!(f, "solver gave no accepted answer: {answer}"),
            Self::Watchdog => f.write_str("solver watchdog expired; there is no verdict"),
            Self::Thread(message) => write!(f, "solver worker failed: {message}"),
        }
    }
}

impl std::error::Error for SolverError {}

impl From<io::Error> for SolverError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// Raw output retained for the independent model parser in `certify`.
#[derive(Debug)]
pub(crate) struct ProcessOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: ExitStatus,
}

impl Solver {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    #[must_use]
    pub const fn binary_digest(&self) -> &[u8; 32] {
        &self.binary_digest
    }

    /// Run the goal with statistics and return only an exact `sat` or `unsat` answer.
    pub fn ask(&self, script: &str, watchdog: Duration) -> Result<Verdict, SolverError> {
        ask(self, script, watchdog)
    }
}

/// Find Z3 once, pin version 4.16.0, and hash the selected binary.
pub fn find() -> Result<Solver, SolverError> {
    let path = locate()?;
    let version_output = Command::new(&path)
        .arg("--version")
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    if !version_output.status.success() || !version_output.stderr.is_empty() {
        return Err(SolverError::Version("version command failed".to_owned()));
    }
    let version = parse_version(&version_output.stdout)?;
    let binary_digest = file_digest(&path)?;
    Ok(Solver {
        path,
        version,
        binary_digest,
    })
}

/// Ask one fresh solver process. A watchdog expiration always returns `Err(Watchdog)`.
pub fn ask(solver: &Solver, script: &str, watchdog: Duration) -> Result<Verdict, SolverError> {
    let output = run(solver, script, watchdog, true)?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(SolverError::InvalidOutput);
    }
    parse_verdict(&output.stdout)
}

/// Execute a script without interpreting its answer. Model generation uses `stats = false`.
pub(crate) fn run(
    solver: &Solver,
    script: &str,
    watchdog: Duration,
    stats: bool,
) -> Result<ProcessOutput, SolverError> {
    let script_len = u64::try_from(script.len()).map_err(|_| SolverError::OutputTooLarge)?;
    if script_len > MAX_SCRIPT_BYTES || !script.is_ascii() {
        return Err(SolverError::OutputTooLarge);
    }
    let mut command = Command::new(&solver.path);
    command
        .arg("-in")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stats {
        command.arg("-st");
    }
    let mut child = command.spawn()?;
    execute(&mut child, script.as_bytes(), watchdog)
}

fn execute(
    child: &mut Child,
    script: &[u8],
    watchdog: Duration,
) -> Result<ProcessOutput, SolverError> {
    let stdin = child.stdin.take().ok_or(SolverError::InvalidOutput)?;
    let stdout = child.stdout.take().ok_or(SolverError::InvalidOutput)?;
    let stderr = child.stderr.take().ok_or(SolverError::InvalidOutput)?;
    let writer = spawn_writer(stdin, script.to_vec())?;
    let out_reader = spawn_reader(stdout)?;
    let err_reader = spawn_reader(stderr)?;
    let started = Instant::now();
    let timed_out = loop {
        if started.elapsed() >= watchdog {
            child.kill()?;
            let _status = child.wait()?;
            break true;
        }
        if child.try_wait()?.is_some() {
            break false;
        }
        thread::sleep(POLL_INTERVAL);
    };
    let write_result = receive(writer)?;
    let stdout = receive(out_reader)??;
    let stderr = receive(err_reader)??;
    let status = child.wait()?;
    if timed_out {
        return Err(SolverError::Watchdog);
    }
    write_result?;
    Ok(ProcessOutput {
        stdout,
        stderr,
        status,
    })
}

fn spawn_writer(
    mut stdin: impl Write + Send + 'static,
    bytes: Vec<u8>,
) -> Result<JoinHandle<io::Result<()>>, SolverError> {
    thread::Builder::new()
        .name("flow-z3-stdin".to_owned())
        .spawn(move || {
            stdin.write_all(&bytes)?;
            stdin.flush()
        })
        .map_err(SolverError::from)
}

fn spawn_reader(
    reader: impl Read + Send + 'static,
) -> Result<JoinHandle<io::Result<Vec<u8>>>, SolverError> {
    thread::Builder::new()
        .name("flow-z3-output".to_owned())
        .spawn(move || {
            let limit = MAX_OUTPUT_BYTES.checked_add(1).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "output bound overflow")
            })?;
            let mut bytes = Vec::new();
            reader.take(limit).read_to_end(&mut bytes)?;
            let length = u64::try_from(bytes.len())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "output length"))?;
            if length > MAX_OUTPUT_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "output too large",
                ));
            }
            Ok(bytes)
        })
        .map_err(SolverError::from)
}

fn receive<T>(handle: JoinHandle<T>) -> Result<T, SolverError> {
    handle
        .join()
        .map_err(|_| SolverError::Thread("worker panicked".to_owned()))
}

fn parse_version(bytes: &[u8]) -> Result<String, SolverError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SolverError::InvalidOutput)?;
    let rest = text
        .strip_prefix("Z3 version 4.16.0")
        .ok_or_else(|| SolverError::Version(text.to_owned()))?;
    if rest != "\n" && rest != " - 64 bit\n" {
        return Err(SolverError::Version(text.to_owned()));
    }
    Ok("4.16.0".to_owned())
}

fn locate() -> Result<PathBuf, SolverError> {
    let path = env::var_os("PATH").ok_or(SolverError::NotFound)?;
    for directory in env::split_paths(&path) {
        let candidate = directory.join("z3");
        if candidate.is_file() {
            return candidate.canonicalize().map_err(SolverError::from);
        }
    }
    Err(SolverError::NotFound)
}

fn file_digest(path: &Path) -> Result<[u8; 32], SolverError> {
    let file = File::open(path)?;
    let limit = MAX_BINARY_BYTES
        .checked_add(1)
        .ok_or(SolverError::OutputTooLarge)?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    let length = u64::try_from(bytes.len()).map_err(|_| SolverError::OutputTooLarge)?;
    if length > MAX_BINARY_BYTES {
        return Err(SolverError::OutputTooLarge);
    }
    Ok(Sha256::digest(&bytes).into())
}

fn parse_verdict(bytes: &[u8]) -> Result<Verdict, SolverError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SolverError::InvalidOutput)?;
    let (answer, rest) = if let Some(rest) = text.strip_prefix("sat\n") {
        (Answer::Sat, rest)
    } else if let Some(rest) = text.strip_prefix("unsat\n") {
        (Answer::Unsat, rest)
    } else {
        let answer = text.lines().next().unwrap_or("");
        return Err(SolverError::InvalidAnswer(answer.to_owned()));
    };
    let tokens = lex_stats(rest)?;
    let rlimit_count = find_rlimit(&tokens)?;
    Ok(Verdict {
        answer,
        rlimit_count,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Atom(String),
}

fn lex_stats(text: &str) -> Result<Vec<Token>, SolverError> {
    let mut tokens = Vec::new();
    let mut atom = String::new();
    let mut depth = 0_u64;
    let mut roots = 0_u64;
    for character in text.chars() {
        match character {
            '(' => {
                finish_atom(&mut atom, &mut tokens);
                depth = depth.checked_add(1).ok_or(SolverError::InvalidOutput)?;
                if depth == 1 {
                    roots = roots.checked_add(1).ok_or(SolverError::InvalidOutput)?;
                }
                tokens.push(Token::Open);
            }
            ')' => {
                finish_atom(&mut atom, &mut tokens);
                depth = depth.checked_sub(1).ok_or(SolverError::InvalidOutput)?;
                tokens.push(Token::Close);
            }
            c if c.is_whitespace() => finish_atom(&mut atom, &mut tokens),
            c if c.is_ascii() && !c.is_control() => atom.push(c),
            _ => return Err(SolverError::InvalidOutput),
        }
    }
    finish_atom(&mut atom, &mut tokens);
    if depth != 0 || roots != 1 {
        return Err(SolverError::InvalidOutput);
    }
    Ok(tokens)
}

fn finish_atom(atom: &mut String, tokens: &mut Vec<Token>) {
    if !atom.is_empty() {
        tokens.push(Token::Atom(std::mem::take(atom)));
    }
}

fn find_rlimit(tokens: &[Token]) -> Result<u64, SolverError> {
    if tokens.first() != Some(&Token::Open) || tokens.last() != Some(&Token::Close) {
        return Err(SolverError::InvalidOutput);
    }
    let inner_len = tokens
        .len()
        .checked_sub(2)
        .ok_or(SolverError::InvalidOutput)?;
    let mut iter = tokens.iter().skip(1).take(inner_len);
    let mut found = None;
    while let Some(key) = iter.next() {
        let Token::Atom(key) = key else {
            return Err(SolverError::InvalidOutput);
        };
        if !key.starts_with(':') {
            return Err(SolverError::InvalidOutput);
        }
        let Some(Token::Atom(value)) = iter.next() else {
            return Err(SolverError::InvalidOutput);
        };
        if key == ":rlimit-count" {
            if found.is_some() {
                return Err(SolverError::InvalidOutput);
            }
            found = Some(
                value
                    .parse::<u64>()
                    .map_err(|_| SolverError::InvalidOutput)?,
            );
        }
    }
    found.ok_or(SolverError::InvalidOutput)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn must<T, E>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(_) => std::process::abort(),
        }
    }

    #[test]
    fn parses_exact_answers_and_rlimit() {
        let verdict = must(parse_verdict(b"sat\n(:memory 1.0 :rlimit-count 74)\n"));
        assert_eq!(
            verdict,
            Verdict {
                answer: Answer::Sat,
                rlimit_count: 74
            }
        );
        let verdict = must(parse_verdict(b"unsat\n(:rlimit-count 9)\n"));
        assert_eq!(verdict.answer, Answer::Unsat);
        assert_eq!(verdict.rlimit_count, 9);
    }

    #[test]
    fn refuses_other_words_and_malformed_statistics() {
        assert!(matches!(
            parse_verdict(b"unknown\n"),
            Err(SolverError::InvalidAnswer(_))
        ));
        assert!(matches!(
            parse_verdict(b"satellite\n"),
            Err(SolverError::InvalidAnswer(_))
        ));
        assert_eq!(
            parse_verdict(b"sat\n(:memory 1.0)\n"),
            Err(SolverError::InvalidOutput)
        );
        assert_eq!(
            parse_verdict(b"sat\n(:rlimit-count 1) trailing\n"),
            Err(SolverError::InvalidOutput)
        );
        assert_eq!(
            parse_verdict(b"sat\n(:rlimit-count -1)\n"),
            Err(SolverError::InvalidOutput)
        );
    }

    #[test]
    fn discovers_pinned_z3_and_answers_one_goal() {
        let solver = must(find());
        assert_eq!(solver.version(), "4.16.0");
        assert_ne!(solver.binary_digest(), &[0; 32]);
        let script = concat!(
            "(set-option :auto_config false)\n",
            "(set-option :smt.random_seed 0)\n",
            "(set-option :sat.random_seed 0)\n",
            "(set-option :parallel.enable false)\n",
            "(set-option :timeout 4294967295)\n",
            "(set-option :rlimit 20000000)\n",
            "(set-logic QF_LIA)\n",
            "(declare-const x Int)\n",
            "(assert (> x 0))\n",
            "(assert (< x 0))\n",
            "(check-sat)\n",
        );
        let first = must(solver.ask(script, Duration::from_secs(10)));
        let second = must(solver.ask(script, Duration::from_secs(10)));
        assert_eq!(first, second);
        assert_eq!(first.answer, Answer::Unsat);
    }

    #[test]
    fn watchdog_has_no_verdict() {
        let solver = must(find());
        let result = solver.ask("(check-sat)\n", Duration::ZERO);
        assert_eq!(result, Err(SolverError::Watchdog));
    }
}
