mod generate;
mod replay;

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const SCHEMA_VERSION: u32 = 1;
const MAX_DOCUMENT_BYTES: u64 = 1_048_576;
const MAX_SIGNATURE_BYTES: usize = 4_096;
const MAX_NAME_BYTES: usize = 255;
const REPRO_DIR: &str = "repros";
const USAGE: &str = "usage: quality-repro repro shrink --failure <log> | repro run <repro-file> | prop-test new <name> | fuzz-target new <name>";

const EXIT_PASS: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_ERROR: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum DocKind {
    FailureRecord,
    Repro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Source {
    Fuzz,
    WorkflowReplay,
    PropertyTest,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Document {
    kind: DocKind,
    schema_version: u32,
    source: Source,
    signature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    test: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    case: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artifact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    db: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    events: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum JournalSource {
    Database(String),
    Records(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Subject {
    Property(replay::property::Property),
    Fuzz {
        target: String,
        path: String,
    },
    Workflow {
        run_id: String,
        journal: JournalSource,
    },
}

struct Verdict {
    pass: bool,
    report: serde_json::Value,
}

impl Verdict {
    fn emit(&self) -> ExitCode {
        emit(&self.report, if self.pass { EXIT_PASS } else { EXIT_FAIL })
    }
}

impl Document {
    fn subject(&self) -> Result<Subject, String> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported schema_version {}",
                self.schema_version
            ));
        }
        if self.signature.trim().is_empty() || self.signature.len() > MAX_SIGNATURE_BYTES {
            return Err(format!("signature must be 1..={MAX_SIGNATURE_BYTES} bytes"));
        }
        if self.source != Source::PropertyTest
            && (self.package.is_some()
                || self.test.is_some()
                || self.seed.is_some()
                || self.case.is_some())
        {
            return Err("only property-test documents may set package, test, seed or case".into());
        }
        match self.source {
            Source::PropertyTest => replay::property::Property::parse(self).map(Subject::Property),
            Source::Fuzz => {
                if self.run_id.is_some() || self.db.is_some() || self.events.is_some() {
                    return Err("fuzz documents must not set run_id or db".to_owned());
                }
                let target = required(&self.target, "target")?;
                if !valid_name(&target) {
                    return Err(format!("invalid fuzz target `{target}`"));
                }
                let path = match self.kind {
                    DocKind::FailureRecord => {
                        if self.input.is_some() {
                            return Err("failure records must not set input".to_owned());
                        }
                        required(&self.artifact, "artifact")?
                    }
                    DocKind::Repro => {
                        if self.artifact.is_some() {
                            return Err("repros must not set artifact".to_owned());
                        }
                        required(&self.input, "input")?
                    }
                };
                Ok(Subject::Fuzz { target, path })
            }
            Source::WorkflowReplay => {
                if self.target.is_some() || self.artifact.is_some() || self.input.is_some() {
                    return Err(
                        "workflow-replay documents must not set target, artifact or input"
                            .to_owned(),
                    );
                }
                let journal = match (&self.db, &self.events) {
                    (Some(db), None) if self.kind == DocKind::FailureRecord && !db.is_empty() => {
                        JournalSource::Database(db.clone())
                    }
                    (None, Some(records)) if !records.is_empty() => {
                        JournalSource::Records(records.clone())
                    }
                    _ => return Err("expected journal records or a failure database".into()),
                };
                Ok(Subject::Workflow {
                    run_id: required(&self.run_id, "run_id")?,
                    journal,
                })
            }
        }
    }
}

pub(crate) fn run(args: &[&str]) -> ExitCode {
    match args {
        ["repro", "shrink", "--failure", path] => with_root(|root| shrink(root, Path::new(path))),
        ["repro", "run", path] => with_root(|root| run_repro(root, Path::new(path))),
        [kind @ ("prop-test" | "fuzz-target"), "new", name] => new_scaffold(kind, name),
        _ => error(USAGE),
    }
}

fn with_root(action: impl FnOnce(&Path) -> ExitCode) -> ExitCode {
    match std::env::current_dir() {
        Ok(root) => action(&root),
        Err(err) => error(&format!("current directory: {err}")),
    }
}

fn shrink(root: &Path, failure: &Path) -> ExitCode {
    let doc = match load(failure, DocKind::FailureRecord) {
        Ok(doc) => doc,
        Err(err) => return error(&err),
    };
    let subject = match doc.subject() {
        Ok(subject) => subject,
        Err(err) => return error(&err),
    };
    match replay::shrink(root, &doc.signature, &subject) {
        Ok(verdict) => verdict.emit(),
        Err(err) => error(&err),
    }
}

fn run_repro(root: &Path, repro: &Path) -> ExitCode {
    let doc = match load(repro, DocKind::Repro) {
        Ok(doc) => doc,
        Err(err) => return error(&err),
    };
    let subject = match doc.subject() {
        Ok(subject) => subject,
        Err(err) => return error(&err),
    };
    match replay::run(root, &doc.signature, &subject) {
        Ok(verdict) => verdict.emit(),
        Err(err) => error(&err),
    }
}

fn new_scaffold(kind: &str, name: &str) -> ExitCode {
    match generate::create(kind, name) {
        Ok(value) => emit(&value, EXIT_PASS),
        Err(err) => error(&err),
    }
}

fn load(path: &Path, want: DocKind) -> Result<Document, String> {
    let shown = path.display();
    let meta = fs::metadata(path).map_err(|err| format!("{shown}: {err}"))?;
    if !meta.is_file() || meta.len() > MAX_DOCUMENT_BYTES {
        return Err(format!(
            "{shown}: expected regular file of at most {MAX_DOCUMENT_BYTES} bytes"
        ));
    }
    let mut text = String::new();
    let bytes = fs::File::open(path)
        .and_then(|file| {
            file.take(MAX_DOCUMENT_BYTES.saturating_add(1))
                .read_to_string(&mut text)
        })
        .map_err(|err| format!("{shown}: {err}"))?;
    if !u64::try_from(bytes).is_ok_and(|n| n <= MAX_DOCUMENT_BYTES) {
        return Err(format!("{shown}: larger than {MAX_DOCUMENT_BYTES} bytes"));
    }
    let doc: Document =
        serde_yaml::from_str(&text).map_err(|err| format!("{shown}: invalid document: {err}"))?;
    if doc.kind != want {
        return Err(format!(
            "{shown}: expected kind {want:?}, found {:?}",
            doc.kind
        ));
    }
    Ok(doc)
}

fn required(field: &Option<String>, name: &str) -> Result<String, String> {
    field
        .clone()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing field `{name}`"))
}

fn confined(root: &Path, rel: &str, base: &str) -> Result<PathBuf, String> {
    let plain = !rel.is_empty()
        && Path::new(rel).components().all(
            |part| matches!(part, Component::Normal(name) if name.to_str().is_some_and(valid_name)),
        );
    if !plain {
        return Err(format!("unsafe path `{rel}`"));
    }
    let base_dir = fs::canonicalize(root.join(base)).map_err(|err| format!("{base}: {err}"))?;
    let full = fs::canonicalize(root.join(rel)).map_err(|err| format!("{rel}: {err}"))?;
    if !base_dir.starts_with(root)
        || full == base_dir
        || !full.starts_with(&base_dir)
        || !full.is_file()
    {
        return Err(format!("`{rel}` is outside {base}"));
    }
    Ok(full)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_BYTES
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn status(pass: bool) -> &'static str {
    if pass { "pass" } else { "fail" }
}

fn emit(value: &serde_json::Value, code: u8) -> ExitCode {
    let Ok(line) = serde_json::to_string(value) else {
        return ExitCode::from(EXIT_ERROR);
    };
    if writeln!(io::stdout().lock(), "{line}").is_err() {
        return ExitCode::from(EXIT_ERROR);
    }
    ExitCode::from(code)
}

fn error(message: &str) -> ExitCode {
    emit(
        &serde_json::json!({"status": "fail", "error": message}),
        EXIT_ERROR,
    )
}
