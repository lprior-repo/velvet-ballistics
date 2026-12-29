use serde_json::{Value, json};
use std::ffi::{OsStr, OsString};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use std::{fs::File, io::Read, path::Path};
const COMMAND_TIMEOUT: Duration = Duration::from_secs(900);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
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
    pub(super) fn from(captured: Captured, signature: &str) -> Self {
        Self {
            reproduced: !captured.timed_out
                && (captured.signal.is_some() || captured.exit_code.is_some_and(|code| code != 0))
                && captured.output.contains(signature),
            captured,
        }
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
        output: read_output(log)?,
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

fn read_output(log: &Path) -> Result<String, String> {
    let mut file = File::open(log).map_err(|err| format!("{}: {err}", log.display()))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|err| format!("{}: {err}", log.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn tail(text: &str) -> String {
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::tail;

    #[cfg(unix)]
    #[test]
    fn replay_matches_only_complete_failure_signatures_before_long_output() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|err| err.to_string())?;
        let log = dir.path().join("replay.log");
        for (diagnostic, status, expected) in [
            ("failure: step 42", "1", true),
            ("failure: step 4", "1", false),
            ("failure: step 42", "0", false),
        ] {
            let script = r#"printf '%s\n' "$1" >&2; printf '%016384d' 0; exit "$2""#;
            let args = ["-c", script, "replay", diagnostic, status];
            let captured = super::run_bounded("sh", args, dir.path(), &log)?;
            let raw = std::fs::read_to_string(&log).map_err(|err| err.to_string())?;
            if raw != format!("{diagnostic}\n{}", "0".repeat(16_384)) {
                return Err(format!(
                    "unexpected replay log for {diagnostic:?}, status {status}"
                ));
            }
            if captured.output != raw {
                return Err("captured output differs from replay log".into());
            }
            let attempt = super::Attempt::from(captured, "failure: step 42");
            if attempt.reproduced != expected {
                return Err(format!(
                    "expected reproduced={expected} for {diagnostic:?}, status {status}"
                ));
            }
            if attempt.json().get("output_tail") != Some(&serde_json::json!(raw)) {
                return Err("output_tail differs from replay log".into());
            }
        }
        Ok(())
    }

    #[test]
    fn preserves_signature_before_eight_kibibytes() {
        let text = format!("signature\n{}", "x".repeat(8_192));
        assert!(tail(&text).starts_with("signature"));
        assert_eq!(tail(&text).len(), text.len());
    }
}
