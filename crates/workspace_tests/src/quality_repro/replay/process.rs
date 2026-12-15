use serde_json::{Value, json};
use std::ffi::{OsStr, OsString};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::Path,
};
const COMMAND_TIMEOUT: Duration = Duration::from_secs(900);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const OUTPUT_TAIL_BYTES: usize = 8_192;
const MARKER: &str = "minimal failing input: ";
const MAX_CASE_BYTES: usize = 4_096;
pub(super) struct Captured {
    pub(super) exit_code: Option<i32>,
    signal: Option<i32>,
    pub(super) timed_out: bool,
    pub(super) output: String,
}

impl Captured {
    pub(super) fn json(&self) -> Value {
        json!({
            "exit_code": self.exit_code,
            "signal": self.signal,
            "timed_out": self.timed_out,
            "output_tail": tail(&self.output),
        })
    }
}

pub(super) struct Attempt {
    pub(super) reproduced: bool,
    captured: Captured,
}

impl Attempt {
    pub(super) fn from(captured: Captured, log: &Path, signature: &str) -> Result<Self, String> {
        let reproduced = !captured.timed_out
            && (captured.signal.is_some() || captured.exit_code.is_some_and(|code| code != 0))
            && log_contains(log, signature)?;
        Ok(Self { reproduced, captured })
    }

    pub(super) fn from_diagnostic(
        captured: Captured,
        log: &Path,
        test: &str,
        signature: &str,
    ) -> Result<Self, String> {
        let reproduced = !captured.timed_out
            && (captured.signal.is_some() || captured.exit_code.is_some_and(|code| code != 0))
            && diagnostic_contains(log, test, signature)?;
        Ok(Self { reproduced, captured })
    }

    pub(super) fn json(&self) -> Value {
        let mut value = self.captured.json();
        if let Value::Object(map) = &mut value {
            map.insert("reproduced".to_owned(), json!(self.reproduced));
        }
        value
    }
}

pub(super) fn run_bounded<I, S>(
    program: &str,
    args: I,
    cwd: &Path,
    log: &Path,
) -> Result<Captured, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_bounded_with_env(program, args, cwd, log, &[])
}

pub(super) fn run_bounded_with_env<I, S>(
    program: &str,
    args: I,
    cwd: &Path,
    log: &Path,
    env: &[(&str, OsString)],
) -> Result<Captured, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let out = File::create(log).map_err(|err| format!("{}: {err}", log.display()))?;
    let err = out
        .try_clone()
        .map_err(|err| format!("{}: {err}", log.display()))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    for (key, value) in env {
        command.env(key, value);
    }
    own_process_group(&mut command);
    let mut child = command
        .spawn()
        .map_err(|err| format!("spawn {program}: {err}"))?;

    let started = Instant::now();
    let (exit_code, signal, timed_out) = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|err| format!("wait {program}: {err}"))?
        {
            break (status.code(), exit_signal(status), false);
        }
        if started.elapsed() >= COMMAND_TIMEOUT {
            terminate_process_group(&mut child)?;
            let status = child
                .wait()
                .map_err(|err| format!("wait {program}: {err}"))?;
            break (status.code(), exit_signal(status), true);
        }
        thread::sleep(POLL_INTERVAL);
    };

    Ok(Captured {
        exit_code,
        signal,
        timed_out,
        output: read_output_tail(log)?,
    })
}

#[cfg(unix)]
fn own_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn own_process_group(_command: &mut Command) {}

#[cfg(unix)]
fn terminate_process_group(child: &mut Child) -> Result<(), String> {
    let status = Command::new("kill")
        .args(["-KILL", "--", format!("-{}", child.id()).as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|err| format!("kill group {}: {err}", child.id()))?;
    if !status.success() {
        child.kill().map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn terminate_process_group(child: &mut Child) -> Result<(), String> {
    child
        .kill()
        .map_err(|err| format!("kill {}: {err}", child.id()))?;
    Ok(())
}

#[cfg(unix)]
fn exit_signal(status: ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

#[cfg(not(unix))]
fn exit_signal(_status: ExitStatus) -> Option<i32> {
    None
}

fn read_output_tail(log: &Path) -> Result<String, String> {
    let mut file = File::open(log).map_err(|err| format!("{}: {err}", log.display()))?;
    let len = file
        .metadata()
        .map_err(|err| format!("{}: {err}", log.display()))?
        .len();
    let tail_bytes = u64::try_from(OUTPUT_TAIL_BYTES).map_err(|err| err.to_string())?;
    let start = len.saturating_sub(tail_bytes);
    file.seek(SeekFrom::Start(start))
        .map_err(|err| format!("{}: {err}", log.display()))?;
    let mut bytes = Vec::new();
    file.take(tail_bytes)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("{}: {err}", log.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn tail(text: &str) -> String {
    let start = text.ceil_char_boundary(text.len().saturating_sub(OUTPUT_TAIL_BYTES));
    text.get(start..).map_or_else(String::new, str::to_owned)
}

pub(super) fn log_contains(log: &Path, needle: &str) -> Result<bool, String> {
    let shown = log.display().to_string();
    let file = File::open(log).map_err(|err| format!("{shown}: {err}"))?;
    let mut lines = BufReader::new(file).lines();
    while let Some(line) = lines.next() {
        let line = line.map_err(|err| format!("{shown}: {err}"))?;
        if line.contains(needle) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn diagnostic_contains(
    log: &Path,
    test: &str,
    needle: &str,
) -> Result<bool, String> {
    let shown = log.display().to_string();
    let file = File::open(log).map_err(|err| format!("{shown}: {err}"))?;
    let mut lines = BufReader::new(file).lines();
    let mut in_diagnostic = false;
    while let Some(line) = lines.next() {
        let line = line.map_err(|err| format!("{shown}: {err}"))?;
        if !in_diagnostic {
            if panicking_test_name(&line).is_some_and(|name| name == test) {
                in_diagnostic = true;
            }
            continue;
        }
        if line.starts_with(MARKER)
            || line.starts_with("failures:")
            || line.starts_with("test result:")
        {
            return Ok(false);
        }
        if line.contains(needle) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn minimal_case(log: &Path, test: &str) -> Result<String, String> {
    let shown = log.display().to_string();
    let file = File::open(log).map_err(|err| format!("{shown}: {err}"))?;
    let mut lines = BufReader::new(file).lines();
    let mut panicking: Option<String> = None;
    let mut case: Option<String> = None;
    while let Some(line) = lines.next() {
        let line = line.map_err(|err| format!("{shown}: {err}"))?;
        if let Some(current) = case.as_mut() {
            if line.starts_with('\t') {
                break;
            }
            if current.len().saturating_add(1).saturating_add(line.len()) > MAX_CASE_BYTES {
                return Err(format!(
                    "minimal failing input in {shown} exceeds {MAX_CASE_BYTES} bytes"
                ));
            }
            current.push('\n');
            current.push_str(&line);
            continue;
        }
        if let Some(name) = panicking_test_name(&line) {
            panicking = Some(name);
            continue;
        }
        if let Some(rest) = line.strip_prefix(MARKER) {
            match panicking.as_deref() {
                Some(name) if name == test => {}
                Some(name) => {
                    return Err(format!(
                        "minimal failing input in {shown} belongs to test `{name}`, expected `{test}`"
                    ));
                }
                None => {
                    return Err(format!(
                        "minimal failing input in {shown} has no preceding panic line"
                    ));
                }
            }
            if rest.is_empty() {
                return Err(format!("minimal failing input in {shown} is empty"));
            }
            if rest.len() > MAX_CASE_BYTES {
                return Err(format!(
                    "minimal failing input in {shown} exceeds {MAX_CASE_BYTES} bytes"
                ));
            }
            case = Some(rest.to_owned());
        }
    }
    case.ok_or_else(|| format!("no `{MARKER}` marker in replay output {shown}"))
}

fn panicking_test_name(line: &str) -> Option<String> {
    let rest = line.strip_prefix("thread '")?;
    let end = rest.find('\'')?;
    let name = rest.get(..end)?;
    rest.get(end..)?
        .contains("panicked at")
        .then(|| name.to_owned())
}
