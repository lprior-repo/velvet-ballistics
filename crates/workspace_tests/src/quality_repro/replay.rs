use super::{
    DocKind, Document, MAX_NAME_BYTES, REPRO_DIR, SCHEMA_VERSION, Source, Subject, TargetKind,
    Verdict, confined, status, valid_name,
};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};
mod fuzz;
mod process;
mod property;
mod shrink;
mod workflow;
use fuzz::{ensure_target, replay_fuzz};
use property::{run as run_property, shrink as shrink_property};
use shrink::shrink_fuzz;
const WORK_DIR: &str = "target/quality-repro";
const FUZZ_DIR: &str = "fuzz";
const ARTIFACT_DIR: &str = "fuzz/artifacts";
const BUILD_SUBDIR: &str = "fuzz-build";
const PROPERTY_BUILD_SUBDIR: &str = "property-build";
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
        Subject::Workflow { run_id, journal } => {
            workflow::run(root, signature, run_id, journal, false)
        }
        Subject::PropertyTest {
            package,
            target,
            kind,
            test,
            seed,
            case,
        } => run_property(
            root, signature, package, target, *kind, test, *seed, case.as_deref(),
        ),
    }
}

pub(crate) fn shrink(root: &Path, signature: &str, subject: &Subject) -> Result<Verdict, String> {
    match subject {
        Subject::Fuzz { target, path } => shrink_fuzz(root, signature, target, path),
        Subject::Workflow { run_id, journal } => {
            workflow::run(root, signature, run_id, journal, true)
        }
        Subject::PropertyTest {
            package,
            target,
            kind,
            test,
            seed,
            ..
        } => {
            shrink_property(root, signature, package, target, *kind, test, *seed)
        }
    }
}

pub(super) fn declared<'a>(manifest: &'a str, header: &str) -> impl Iterator<Item = &'a str> {
    let mut in_section = false;
    manifest.lines().map(str::trim).filter_map(move |line| {
        if line.starts_with('[') {
            in_section = line == header;
            return None;
        }
        if !in_section {
            return None;
        }
        line.strip_prefix("name")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
            .and_then(|value| value.trim().strip_prefix('"')?.strip_suffix('"'))
    })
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

fn ensure_output_dir(root: &Path) -> Result<(), String> {
    let path = root.join(REPRO_DIR);
    fs::create_dir_all(&path).map_err(|err| err.to_string())?;
    if path.canonicalize().map_err(|err| err.to_string())? != path {
        return Err("refusing redirected repro directory".into());
    }
    Ok(())
}

fn write_repro(root: &Path, name: &str, doc: &Document) -> Result<String, String> {
    ensure_output_dir(root)?;
    let text = serde_yaml::to_string(doc).map_err(|err| err.to_string())?;
    if u64::try_from(text.len()).map_err(|err| err.to_string())? > super::MAX_DOCUMENT_BYTES {
        return Err("repro exceeds the document limit".into());
    }
    let rel = format!("{REPRO_DIR}/{name}.yaml");
    let mut file =
        tempfile::NamedTempFile::new_in(root.join(REPRO_DIR)).map_err(|err| err.to_string())?;
    file.write_all(text.as_bytes())
        .map_err(|err| err.to_string())?;
    file.persist_noclobber(root.join(&rel))
        .map_err(|err| format!("{rel}: {err}"))?;
    Ok(rel)
}
