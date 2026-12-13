//! Bounded replay and shrinking for libFuzzer artifacts and journaled workflow runs.
//!
//! Programs are fixed (`cargo`, then the built fuzz binary); user input only
//! reaches argv as validated names or confined paths. A replay reproduces only
//! when the recorded signature appears in the program's own output; a shrink
//! writes a repro only after the original and the minimized input both
//! reproduce it.

use super::{
    DocKind, Document, REPRO_DIR, SCHEMA_VERSION, Source, Subject, Verdict, confined, status,
    valid_name,
};
use serde_json::{Value, json};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path};
use std::process::{Child, Command, ExitStatus, Stdio};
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
const YAML_SUFFIX: &str = ".yaml";
const BUILD_SUBDIR: &str = "fuzz-build";
const FUZZ_TARGET_TRIPLE: &str = "x86_64-unknown-linux-gnu";
const FUZZ_PROFILE: &str = "release";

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
    let name = repro_name(target, path)?;
    let binary = build_fuzz(root, target)?;
    let original = replay_fuzz_binary(root, &binary, &artifact, signature)?;
    if !original.reproduced {
        return Ok(stage_verdict(
            "original-replay",
            target,
            signature,
            json!({ "replay": original.json() }),
        ));
    }
    let min = reserve_min(root, &name)?;
    let staged = stage_dir(root)?.join(format!("{name}{MIN_SUFFIX}"));
    let (original_bytes, minimized_bytes, replay) =
        match minimize_and_verify(root, signature, target, &artifact, &binary, &staged)? {
            StageOutcome::Failed(verdict) => return Ok(verdict),
            StageOutcome::Reduced {
                original_bytes,
                minimized_bytes,
                replay,
            } => (original_bytes, minimized_bytes, replay),
        };
    let repro = install_minimized(root, &name, &min, &staged, signature, target)?;
    Ok(finish(
        true,
        json!({
            "command": "shrink",
            "source": "fuzz",
            "target": target,
            "signature": signature,
            "repro": repro,
            "input": format!("{REPRO_DIR}/{name}{MIN_SUFFIX}"),
            "original_bytes": original_bytes,
            "minimized_bytes": minimized_bytes,
            "shrunk": minimized_bytes < original_bytes,
            "replay": replay.json(),
        }),
    ))
}

fn repro_name(target: &str, path: &str) -> Result<String, String> {
    let file = Path::new(path)
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| format!("unsafe artifact path `{path}`"))?;
    let name = format!("{target}-{file}");
    for candidate in [
        name.clone(),
        format!("{name}{MIN_SUFFIX}"),
        format!("{name}{YAML_SUFFIX}"),
    ] {
        if !valid_name(&candidate) {
            return Err(format!("repro name `{candidate}` is not a valid file name"));
        }
    }
    Ok(name)
}

fn reserve_min(root: &Path, name: &str) -> Result<std::path::PathBuf, String> {
    let repros = root.join(REPRO_DIR);
    fs::create_dir_all(&repros).map_err(|err| format!("{}: {err}", repros.display()))?;
    let min = repros.join(format!("{name}{MIN_SUFFIX}"));
    if min.try_exists().map_err(|err| err.to_string())? {
        return Err(format!("refusing to overwrite {}", min.display()));
    }
    Ok(min)
}

fn stage_dir(root: &Path) -> Result<std::path::PathBuf, String> {
    let dir = root
        .join(WORK_DIR)
        .join(format!("stage-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    Ok(dir)
}

enum StageOutcome {
    Reduced {
        original_bytes: u64,
        minimized_bytes: u64,
        replay: Attempt,
    },
    Failed(Verdict),
}

fn minimize_and_verify(
    root: &Path,
    signature: &str,
    target: &str,
    artifact: &Path,
    binary: &Path,
    staged: &Path,
) -> Result<StageOutcome, String> {
    let build_dir = root.join(WORK_DIR).join(BUILD_SUBDIR);
    let tmin = tmin_fuzz(root, target, artifact, &build_dir, staged)?;
    if tmin.timed_out || !tmin.exit_code.is_some_and(|code| code == 0) || !staged.is_file() {
        remove_if_exists(staged)?;
        return Ok(StageOutcome::Failed(stage_verdict(
            "tmin",
            target,
            signature,
            json!({
                "reason": "cargo fuzz tmin wrote no minimized input",
                "tmin": tmin.json(),
            }),
        )));
    }
    let original_bytes = file_len(artifact)?;
    let minimized_bytes = file_len(staged)?;
    if minimized_bytes >= original_bytes {
        remove_if_exists(staged)?;
        return Ok(StageOutcome::Failed(stage_verdict(
            "reduction",
            target,
            signature,
            json!({
                "reason": "cargo fuzz tmin did not reduce the input",
                "original_bytes": original_bytes,
                "minimized_bytes": minimized_bytes,
            }),
        )));
    }
    let replay = replay_fuzz_binary(root, binary, staged, signature)?;
    if !replay.reproduced {
        remove_if_exists(staged)?;
        return Ok(StageOutcome::Failed(stage_verdict(
            "verify",
            target,
            signature,
            json!({ "replay": replay.json() }),
        )));
    }
    Ok(StageOutcome::Reduced {
        original_bytes,
        minimized_bytes,
        replay,
    })
}

fn stage_verdict(stage: &str, target: &str, signature: &str, extra: Value) -> Verdict {
    let mut fields = json!({
        "command": "shrink",
        "stage": stage,
        "source": "fuzz",
        "target": target,
        "signature": signature,
    });
    if let (Value::Object(base), Value::Object(extra)) = (&mut fields, extra) {
        base.extend(extra);
    }
    finish(false, fields)
}

fn install_minimized(
    root: &Path,
    name: &str,
    min: &Path,
    staged: &Path,
    signature: &str,
    target: &str,
) -> Result<String, String> {
    fs::rename(staged, min).map_err(|err| format!("{}: {err}", min.display()))?;
    let min_name = format!("{name}{MIN_SUFFIX}");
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
    match write_repro(root, name, &doc) {
        Ok(repro) => Ok(repro),
        Err(err) => {
            remove_if_exists(min)?;
            Err(err)
        }
    }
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

/// Replays one fuzz input: builds the target, then runs the built binary directly.
fn replay_fuzz(
    root: &Path,
    target: &str,
    input: &Path,
    signature: &str,
) -> Result<Attempt, String> {
    let binary = build_fuzz(root, target)?;
    replay_fuzz_binary(root, &binary, input, signature)
}

/// Replays one fuzz input through the built fuzz binary, matching the signature
/// only against the program's own output.
fn replay_fuzz_binary(
    root: &Path,
    binary: &Path,
    input: &Path,
    signature: &str,
) -> Result<Attempt, String> {
    let program = binary
        .to_str()
        .ok_or_else(|| format!("fuzz binary {} is not valid UTF-8", binary.display()))?;
    let mut prefix = OsString::from("-artifact_prefix=");
    prefix.push(root.join(WORK_DIR).as_os_str());
    prefix.push(std::path::MAIN_SEPARATOR_STR);
    let captured = run_bounded_with_env(
        program,
        [input.as_os_str(), prefix.as_os_str()],
        &root.join(FUZZ_DIR),
        &log_path(root, "replay-fuzz")?,
        &sanitizer_environment(),
    )?;
    Ok(Attempt::from(captured, signature))
}

/// Builds the fuzz target with `cargo fuzz build` into a scratch target dir
/// and returns the path of the produced binary.
fn build_fuzz(root: &Path, target: &str) -> Result<std::path::PathBuf, String> {
    let build_dir = root.join(WORK_DIR).join(BUILD_SUBDIR);
    let captured = run_bounded(
        CARGO,
        [
            OsStr::new("fuzz"),
            OsStr::new("build"),
            OsStr::new(target),
            OsStr::new("--target-dir"),
            build_dir.as_os_str(),
            OsStr::new("--target"),
            OsStr::new(FUZZ_TARGET_TRIPLE),
        ],
        &root.join(FUZZ_DIR),
        &log_path(root, "build-fuzz")?,
    )?;
    if captured.timed_out || !captured.exit_code.is_some_and(|code| code == 0) {
        return Err(format!(
            "cargo fuzz build failed for `{target}`: {}",
            tail(&captured.output)
        ));
    }
    let binary = build_dir
        .join(FUZZ_TARGET_TRIPLE)
        .join(FUZZ_PROFILE)
        .join(target);
    if !binary.is_file() {
        return Err(format!(
            "fuzz binary {} is missing after build",
            binary.display()
        ));
    }
    Ok(binary)
}

/// Runs `cargo fuzz tmin` for one artifact, staging the minimized input at
/// `staged` instead of writing it into the repo.
fn tmin_fuzz(
    root: &Path,
    target: &str,
    artifact: &Path,
    build_dir: &Path,
    staged: &Path,
) -> Result<Captured, String> {
    let mut exact = OsString::from("-exact_artifact_path=");
    exact.push(staged.as_os_str());
    let mut prefix = OsString::from("-artifact_prefix=");
    prefix.push(root.join(WORK_DIR).as_os_str());
    prefix.push(std::path::MAIN_SEPARATOR_STR);
    run_bounded(
        CARGO,
        [
            OsStr::new("fuzz"),
            OsStr::new("tmin"),
            OsStr::new("--target-dir"),
            build_dir.as_os_str(),
            OsStr::new("--target"),
            OsStr::new(FUZZ_TARGET_TRIPLE),
            OsStr::new(target),
            artifact.as_os_str(),
            OsStr::new("--"),
            exact.as_os_str(),
            prefix.as_os_str(),
        ],
        &root.join(FUZZ_DIR),
        &log_path(root, "tmin")?,
    )
}

/// Mirrors cargo-fuzz's sanitizer environment so direct binary runs see the
/// same `ASAN_OPTIONS` as `cargo fuzz run`.
fn sanitizer_environment() -> Vec<(&'static str, OsString)> {
    let mut options = std::env::var("ASAN_OPTIONS").unwrap_or_default();
    if !options.is_empty() {
        options.push(':');
    }
    options.push_str("detect_odr_violation=0");
    vec![("ASAN_OPTIONS", options.into())]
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
    signal: Option<i32>,
    timed_out: bool,
    output: String,
}

impl Captured {
    fn json(&self) -> Value {
        json!({
            "exit_code": self.exit_code,
            "signal": self.signal,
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
/// captured to a log file, and the whole process group killed and reaped
/// after `COMMAND_TIMEOUT`.
fn run_bounded<I, S>(program: &str, args: I, cwd: &Path, log: &Path) -> Result<Captured, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    run_bounded_with_env(program, args, cwd, log, &[])
}

fn run_bounded_with_env<I, S>(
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

/// Puts the child in its own process group so the whole tree can be killed.
#[cfg(unix)]
fn own_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn own_process_group(_command: &mut Command) {}

/// Kills the child's whole process group on timeout.
#[cfg(unix)]
fn terminate_process_group(child: &mut Child) -> Result<(), String> {
    Command::new("kill")
        .args(["-KILL", "--", format!("-{}", child.id()).as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|err| format!("kill group {}: {err}", child.id()))?;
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

/// Reads at most the last `OUTPUT_TAIL_BYTES` of a log file.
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

fn tail(text: &str) -> String {
    let start = text.ceil_char_boundary(text.len().saturating_sub(OUTPUT_TAIL_BYTES));
    text.get(start..).map_or_else(String::new, str::to_owned)
}
