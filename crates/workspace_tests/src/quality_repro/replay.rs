//! Bounded replay and shrinking for libFuzzer artifacts and journaled workflow runs.
//!
//! Programs are fixed (`cargo`); user input only reaches argv as validated
//! names or confined paths. A replay reproduces only when the recorded
//! signature appears in its output; a shrink writes a repro only after the
//! original and the minimized input both reproduce it.

use super::{
    DocKind, Document, REPRO_DIR, SCHEMA_VERSION, Source, Subject, Verdict, confined, status,
    valid_name,
};
use serde_json::{Value, json};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const CARGO: &str = "cargo";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(900);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const OUTPUT_TAIL_BYTES: usize = 8_192;
const WORK_DIR: &str = "target/quality-repro";
const FUZZ_DIR: &str = "fuzz";
const ARTIFACT_DIR: &str = "fuzz/artifacts";
const MIN_SUFFIX: &str = ".min";

pub(crate) fn run(root: &Path, signature: &str, subject: &Subject) -> Result<Verdict, String> {
    match subject {
        Subject::Fuzz { target, path } => {
            ensure_target(root, target)?;
            let input = confined(root, path, REPRO_DIR)?;
            let attempt = replay_fuzz(root, target, &input, signature)?;
            Ok(finish(
                attempt.reproduced,
                json!({
                    "command": "run",
                    "source": "fuzz",
                    "target": target,
                    "input": path,
                    "signature": signature,
                    "replay": attempt.json(),
                }),
            ))
        }
        Subject::Workflow { run_id, db } => {
            let attempt = replay_workflow(root, signature, run_id, db)?;
            Ok(finish(
                attempt.reproduced,
                json!({
                    "command": "run",
                    "source": "workflow-replay",
                    "run_id": run_id,
                    "signature": signature,
                    "replay": attempt.json(),
                }),
            ))
        }
    }
}

pub(crate) fn shrink(root: &Path, signature: &str, subject: &Subject) -> Result<Verdict, String> {
    match subject {
        Subject::Fuzz { target, path } => shrink_fuzz(root, signature, target, path),
        Subject::Workflow { run_id, db } => shrink_workflow(root, signature, run_id, db),
    }
}

fn shrink_fuzz(root: &Path, signature: &str, target: &str, path: &str) -> Result<Verdict, String> {
    ensure_target(root, target)?;
    let artifact = confined(root, path, &format!("{ARTIFACT_DIR}/{target}"))?;
    let file = Path::new(path)
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("unsafe artifact path `{path}`"))?;
    let name = format!("{target}-{file}");
    if !valid_name(&name) {
        return Err(format!("repro name `{name}` is not a valid file name"));
    }

    let original = replay_fuzz(root, target, &artifact, signature)?;
    if !original.reproduced {
        return Ok(finish(
            false,
            json!({
                "command": "shrink",
                "stage": "original-replay",
                "source": "fuzz",
                "target": target,
                "signature": signature,
                "replay": original.json(),
            }),
        ));
    }

    let repros = root.join(REPRO_DIR);
    fs::create_dir_all(&repros).map_err(|err| format!("{}: {err}", repros.display()))?;
    let min_name = format!("{name}{MIN_SUFFIX}");
    let min = repros.join(&min_name);
    if min.try_exists().map_err(|err| err.to_string())? {
        return Err(format!("refusing to overwrite {}", min.display()));
    }

    let mut exact = OsString::from("-exact_artifact_path=");
    exact.push(min.as_os_str());
    let tmin = run_bounded(
        CARGO,
        [
            OsStr::new("fuzz"),
            OsStr::new("tmin"),
            OsStr::new(target),
            artifact.as_os_str(),
            OsStr::new("--"),
            exact.as_os_str(),
        ],
        &root.join(FUZZ_DIR),
        &log_path(root, "tmin")?,
    )?;
    if tmin.timed_out || tmin.exit_code != Some(0) || !min.is_file() {
        return Ok(finish(
            false,
            json!({
                "command": "shrink",
                "stage": "tmin",
                "source": "fuzz",
                "target": target,
                "signature": signature,
                "reason": "cargo fuzz tmin wrote no minimized input",
                "tmin": tmin.json(),
            }),
        ));
    }

    let verified = replay_fuzz(root, target, &min, signature)?;
    if !verified.reproduced {
        remove_if_exists(&min)?;
        return Ok(finish(
            false,
            json!({
                "command": "shrink",
                "stage": "verify",
                "source": "fuzz",
                "target": target,
                "signature": signature,
                "replay": verified.json(),
            }),
        ));
    }

    let original_bytes = file_len(&artifact)?;
    let minimized_bytes = file_len(&min)?;
    let doc = Document {
        kind: DocKind::Repro,
        schema_version: SCHEMA_VERSION,
        source: Source::Fuzz,
        signature: signature.to_owned(),
        target: Some(target.to_owned()),
        artifact: None,
        input: Some(format!("{REPRO_DIR}/{min_name}")),
        run_id: None,
        db: None,
    };
    let repro = write_repro(root, &name, &doc)?;
    Ok(finish(
        true,
        json!({
            "command": "shrink",
            "source": "fuzz",
            "target": target,
            "signature": signature,
            "repro": repro,
            "input": format!("{REPRO_DIR}/{min_name}"),
            "original_bytes": original_bytes,
            "minimized_bytes": minimized_bytes,
            "shrunk": minimized_bytes < original_bytes,
            "replay": verified.json(),
        }),
    ))
}

fn shrink_workflow(
    root: &Path,
    signature: &str,
    run_id: &str,
    db: &str,
) -> Result<Verdict, String> {
    let original = replay_workflow(root, signature, run_id, db)?;
    if !original.reproduced {
        return Ok(finish(
            false,
            json!({
                "command": "shrink",
                "stage": "original-replay",
                "source": "workflow-replay",
                "run_id": run_id,
                "signature": signature,
                "replay": original.json(),
            }),
        ));
    }

    let name = format!("workflow-{run_id}");
    if !valid_name(&name) {
        return Err(format!("repro name `{name}` is not a valid file name"));
    }
    let doc = Document {
        kind: DocKind::Repro,
        schema_version: SCHEMA_VERSION,
        source: Source::WorkflowReplay,
        signature: signature.to_owned(),
        target: None,
        artifact: None,
        input: None,
        run_id: Some(run_id.to_owned()),
        db: Some(db.to_owned()),
    };
    let repro = write_repro(root, &name, &doc)?;
    Ok(finish(
        true,
        json!({
            "command": "shrink",
            "source": "workflow-replay",
            "run_id": run_id,
            "signature": signature,
            "repro": repro,
            "minimized": false,
            "replay": original.json(),
        }),
    ))
}

/// Replays one fuzz input through `cargo fuzz run <target> <input>`.
fn replay_fuzz(
    root: &Path,
    target: &str,
    input: &Path,
    signature: &str,
) -> Result<Attempt, String> {
    let log = log_path(root, "replay-fuzz")?;
    // libFuzzer writes crash artifacts to its prefix; keep them out of the repo.
    let mut prefix = OsString::from("-artifact_prefix=");
    prefix.push(root.join(WORK_DIR).as_os_str());
    prefix.push(std::path::MAIN_SEPARATOR_STR);
    let captured = run_bounded(
        CARGO,
        [
            OsStr::new("fuzz"),
            OsStr::new("run"),
            OsStr::new(target),
            input.as_os_str(),
            OsStr::new("--"),
            prefix.as_os_str(),
        ],
        &root.join(FUZZ_DIR),
        &log,
    )?;
    Ok(Attempt::from(captured, signature))
}

/// Replays a journaled run through the velvet-ballistics `replay` command.
fn replay_workflow(
    root: &Path,
    signature: &str,
    run_id: &str,
    db: &str,
) -> Result<Attempt, String> {
    if !valid_name(run_id) {
        return Err(format!("invalid run_id `{run_id}`"));
    }
    if !plain_relative(db) {
        return Err(format!("invalid db path `{db}`"));
    }
    let captured = run_bounded(
        CARGO,
        [
            OsStr::new("run"),
            OsStr::new("--quiet"),
            OsStr::new("-p"),
            OsStr::new("velvet-ballistics"),
            OsStr::new("--bin"),
            OsStr::new("velvet-ballistics"),
            OsStr::new("--"),
            OsStr::new("replay"),
            OsStr::new(run_id),
            OsStr::new("--db"),
            OsStr::new(db),
        ],
        root,
        &log_path(root, "replay-workflow")?,
    )?;
    Ok(Attempt::from(captured, signature))
}

/// Requires `target` to be a `[[bin]]` declared in `fuzz/Cargo.toml`.
fn ensure_target(root: &Path, target: &str) -> Result<(), String> {
    let manifest = root.join(FUZZ_DIR).join("Cargo.toml");
    let text =
        fs::read_to_string(&manifest).map_err(|err| format!("{}: {err}", manifest.display()))?;
    if declared_bins(&text).any(|name| name == target) {
        Ok(())
    } else {
        Err(format!(
            "fuzz target `{target}` is not declared in fuzz/Cargo.toml"
        ))
    }
}

fn declared_bins(manifest: &str) -> impl Iterator<Item = &str> {
    let mut in_bin = false;
    manifest.lines().map(str::trim).filter_map(move |line| {
        if line.starts_with('[') {
            in_bin = line == "[[bin]]";
            return None;
        }
        if !in_bin {
            return None;
        }
        line.strip_prefix("name")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
            .and_then(|value| value.trim().strip_prefix('"')?.strip_suffix('"'))
    })
}

/// Relative path made only of normal components with plain name characters.
/// Leading dots are allowed (database directories); leading dashes are not.
fn plain_relative(db: &str) -> bool {
    !db.is_empty() && Path::new(db).components().all(|part| {
        matches!(part, Component::Normal(name) if name.to_str().is_some_and(|name| {
            !name.starts_with('-')
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        }))
    })
}

fn write_repro(root: &Path, name: &str, doc: &Document) -> Result<String, String> {
    let text = serde_yaml::to_string(doc).map_err(|err| format!("serialize repro: {err}"))?;
    let rel = format!("{REPRO_DIR}/{name}.yaml");
    fs::create_dir_all(root.join(REPRO_DIR)).map_err(|err| err.to_string())?;
    File::create_new(root.join(&rel))
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|err| format!("{rel}: {err}"))?;
    Ok(rel)
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

fn file_len(path: &Path) -> Result<u64, String> {
    fs::metadata(path)
        .map(|meta| meta.len())
        .map_err(|err| format!("{}: {err}", path.display()))
}

fn log_path(root: &Path, stage: &str) -> Result<std::path::PathBuf, String> {
    let dir = root.join(WORK_DIR);
    fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    Ok(dir.join(format!("{stage}-{}.log", std::process::id())))
}

fn finish(pass: bool, fields: Value) -> Verdict {
    let mut report = json!({"status": status(pass)});
    if let (Value::Object(base), Value::Object(extra)) = (&mut report, fields) {
        base.extend(extra);
    }
    Verdict { pass, report }
}

struct Captured {
    exit_code: Option<i32>,
    timed_out: bool,
    output: String,
}

impl Captured {
    fn json(&self) -> Value {
        json!({
            "exit_code": self.exit_code,
            "timed_out": self.timed_out,
            "output_tail": tail(&self.output),
        })
    }
}

struct Attempt {
    reproduced: bool,
    captured: Captured,
}

impl Attempt {
    fn from(captured: Captured, signature: &str) -> Self {
        Self {
            reproduced: !captured.timed_out
                && captured.exit_code.is_some_and(|code| code != 0)
                && captured.output.contains(signature),
            captured,
        }
    }

    fn json(&self) -> Value {
        let mut value = self.captured.json();
        if let Value::Object(map) = &mut value {
            map.insert("reproduced".to_owned(), json!(self.reproduced));
        }
        value
    }
}

/// Runs a fixed program with explicit argv (no shell), stdout and stderr
/// captured to a log file, killed after `COMMAND_TIMEOUT`.
fn run_bounded<I, S>(program: &str, args: I, cwd: &Path, log: &Path) -> Result<Captured, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let out = File::create(log).map_err(|err| format!("{}: {err}", log.display()))?;
    let err = out
        .try_clone()
        .map_err(|err| format!("{}: {err}", log.display()))?;
    let mut child = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|err| format!("spawn {program}: {err}"))?;

    let started = Instant::now();
    let (exit_code, timed_out) = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|err| format!("wait {program}: {err}"))?
        {
            break (status.code(), false);
        }
        if started.elapsed() >= COMMAND_TIMEOUT {
            child
                .kill()
                .map_err(|err| format!("kill {program}: {err}"))?;
            let status = child
                .wait()
                .map_err(|err| format!("wait {program}: {err}"))?;
            break (status.code(), true);
        }
        thread::sleep(POLL_INTERVAL);
    };

    let bytes = fs::read(log).map_err(|err| format!("{}: {err}", log.display()))?;
    Ok(Captured {
        exit_code,
        timed_out,
        output: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

fn tail(text: &str) -> String {
    let start = text.ceil_char_boundary(text.len().saturating_sub(OUTPUT_TAIL_BYTES));
    text.get(start..).map_or_else(String::new, str::to_owned)
}
