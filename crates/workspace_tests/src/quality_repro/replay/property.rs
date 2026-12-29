use super::super::{DocKind, Document, MAX_NAME_BYTES, Source, Verdict, required, valid_name};
use super::{WORK_DIR, finish, log_path, process, write_repro};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

const MAX_CASE: usize = 4096;
const DEFAULT_PACKAGE: &str = "velvet-ballistics-workspace-tests";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Property {
    package: String,
    target: String,
    test: String,
    seed: u64,
    case: Option<String>,
}

pub(crate) fn check_fields(doc: &Document) -> Result<(), String> {
    if doc.source != Source::PropertyTest
        && (doc.package.is_some() || doc.test.is_some() || doc.seed.is_some() || doc.case.is_some())
    {
        return Err("only property-test documents may set package, test, seed or case".into());
    }
    Ok(())
}

impl Property {
    pub(crate) fn parse(doc: &Document) -> Result<Self, String> {
        if doc.run_id.is_some()
            || doc.db.is_some()
            || doc.events.is_some()
            || doc.input.is_some()
            || doc.artifact.is_some()
        {
            return Err("property-test cannot take journal or fuzz inputs".into());
        }
        let package = doc.package.as_deref().unwrap_or(DEFAULT_PACKAGE);
        let target = required(&doc.target, "target")?;
        let test = required(&doc.test, "test")?;
        if !valid_name(package)
            || !valid_name(&target)
            || test.len() > MAX_NAME_BYTES
            || !test.split("::").all(valid_name)
        {
            return Err("invalid property-test selector".into());
        }
        let case = match doc.kind {
            DocKind::FailureRecord if doc.case.is_none() => None,
            DocKind::FailureRecord => {
                return Err("property-test failure records must not set case".into());
            }
            DocKind::Repro => Some(required(&doc.case, "case")?),
        };
        if case
            .as_ref()
            .is_some_and(|s| s.trim().is_empty() || s.len() > MAX_CASE)
        {
            return Err("invalid property-test case size".into());
        }
        Ok(Self {
            package: package.to_owned(),
            target,
            test,
            seed: doc.seed.ok_or("missing field `seed`")?,
            case,
        })
    }

    fn execute(&self, root: &Path, kind: &str) -> Result<process::Captured, String> {
        let mut args = vec!["test", "--locked", "--package", &self.package];
        if kind == "lib" {
            args.push("--lib");
        } else {
            args.extend(["--test", &self.target]);
        }
        args.extend(["--", &self.test, "--exact"]);
        let build = root.join(WORK_DIR).join("property-build");
        process::run_bounded_with_env(
            "cargo",
            args,
            root,
            &log_path(root, "replay-property")?,
            &[
                ("PROPTEST_RNG_SEED", self.seed.to_string().into()),
                ("PROPTEST_DISABLE_FAILURE_PERSISTENCE", "1".into()),
                ("QUALITY_REPRO_MODE", "recorded".into()),
                ("QUALITY_REPRO_REPLAY", "1".into()),
                ("CARGO_TARGET_DIR", build.into_os_string()),
            ],
        )
    }

    pub(super) fn replay(&self, root: &Path, signature: &str) -> Result<Verdict, String> {
        let kind = target_kind(root, &self.package, &self.target)?;
        let name = self.name(kind);
        if self.case.is_none()
            && root
                .join(super::REPRO_DIR)
                .join(format!("{name}.yaml"))
                .exists()
        {
            return Err(format!("repro already published: {name}.yaml"));
        }
        let captured = self.execute(root, kind)?;
        let case = if !captured.timed_out && captured.exit_code.is_some_and(|c| c != 0) {
            counterexample(&captured.output, &self.test, signature)?
        } else {
            None
        };
        let mut attempt = process::Attempt::from(captured, signature);
        attempt.reproduced = case.is_some();
        let shrink = self.case.is_none();
        let mut report = json!({
            "command": if shrink {"shrink"} else {"run"}, "source":"property-test",
            "package": self.package, "target": self.target, "test":self.test, "seed":self.seed,
            "signature":signature, "replay":attempt.json(),
        });
        let fields = report.as_object_mut().ok_or("invalid property report")?;
        let Some(case) = case else {
            fields.insert("stage".into(), json!("original-replay"));
            return Ok(finish(false, report));
        };
        if let Some(recorded) = &self.case {
            if recorded != &case {
                fields.insert("stage".into(), json!("case-replay"));
                fields.insert("recorded_case".into(), json!(recorded));
                fields.insert("replayed_case".into(), json!(case));
                return Ok(finish(false, report));
            }
        } else {
            let doc = self.document(signature, &case);
            fields.insert("case".into(), json!(case));
            fields.insert("repro".into(), json!(write_repro(root, &name, &doc)?));
        }
        Ok(finish(true, report))
    }

    fn document(&self, signature: &str, case: &str) -> Document {
        Document {
            kind: DocKind::Repro,
            schema_version: super::SCHEMA_VERSION,
            source: Source::PropertyTest,
            signature: signature.into(),
            package: Some(self.package.clone()),
            target: Some(self.target.clone()),
            test: Some(self.test.clone()),
            seed: Some(self.seed),
            case: Some(case.into()),
            run_id: None,
            db: None,
            events: None,
            artifact: None,
            input: None,
        }
    }

    fn name(&self, kind: &str) -> String {
        // Hash the original identity before flattening Rust module separators.
        let identity = format!(
            "{}\0{}\0{kind}\0{}\0{}",
            self.package, self.target, self.test, self.seed
        );
        let digest = blake3::hash(identity.as_bytes()).to_hex();
        let mut label = format!(
            "property-{}-{}-{kind}-{}_{}",
            self.package,
            self.target,
            self.test.replace(':', "_"),
            self.seed
        );
        label.truncate(
            MAX_NAME_BYTES
                .saturating_sub("_.yaml".len())
                .saturating_sub(digest.len()),
        );
        format!("{label}_{digest}")
    }
}

#[derive(Deserialize)]
struct Metadata {
    workspace_members: Vec<String>,
    packages: Vec<Package>,
}
#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    targets: Vec<Target>,
}
#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
}

fn target_kind(root: &Path, package: &str, target: &str) -> Result<&'static str, String> {
    let metadata = process::run_bounded(
        "cargo",
        ["metadata", "--locked", "--no-deps", "--format-version", "1"],
        root,
        &log_path(root, "property-metadata")?,
    )?;
    if metadata.timed_out || metadata.exit_code != Some(0) {
        return Err("cargo metadata failed".into());
    }
    // The bounded runner merges stderr. Skip Cargo warnings, not malformed metadata.
    let line = metadata
        .output
        .lines()
        .find(|line| line.starts_with('{'))
        .ok_or("missing cargo metadata")?;
    let meta: Metadata = serde_json::from_str(line).map_err(|e| format!("cargo metadata: {e}"))?;
    let member = meta
        .packages
        .iter()
        .find(|p| p.name == package && meta.workspace_members.contains(&p.id))
        .ok_or_else(|| format!("property-test package `{package}` is not a workspace member"))?;
    let mut kinds = member
        .targets
        .iter()
        .filter(|t| t.name == target)
        .flat_map(|t| &t.kind)
        .filter_map(|k| match k.as_str() {
            "lib" => Some("lib"),
            "test" => Some("test"),
            _ => None,
        });
    match (kinds.next(), kinds.next()) {
        (Some(kind), None) => Ok(kind),
        _ => Err(format!(
            "`{target}` is not a unique lib or test target of package `{package}`"
        )),
    }
}

fn counterexample(output: &str, test: &str, signature: &str) -> Result<Option<String>, String> {
    let failed = format!("test {test} ... FAILED");
    if !output.lines().any(|line| line == failed) {
        return Ok(None);
    }
    let thread = format!("thread '{test}' ");
    let Some(panic) = output
        .lines()
        .rev()
        .find(|line| line.starts_with(&thread) && line.contains("panicked at"))
    else {
        return Ok(None);
    };
    let (_, detail) = output.rsplit_once(panic).ok_or("missing panic")?;
    let mut lines = detail.lines().skip(1).take_while(|line| {
        !line.starts_with("thread '")
            && !line.starts_with("failures:")
            && !line.starts_with("test result:")
    });
    let mut matched = false;
    for line in lines.by_ref() {
        if let Some(first) = line.strip_prefix("minimal failing input: ") {
            if !matched {
                return Ok(None);
            }
            let mut case = first.to_owned();
            for next in lines.by_ref() {
                if next.starts_with("\tsuccesses:") {
                    if case.trim().is_empty() || case.len() > MAX_CASE {
                        return Err("invalid minimal failing input size".into());
                    }
                    return Ok(Some(case));
                }
                if case.len().saturating_add(next.len()) >= MAX_CASE {
                    return Err("oversized minimal failing input".into());
                }
                case.push('\n');
                case.push_str(next);
            }
            break;
        }
        matched |= line.contains(signature);
    }
    if matched {
        Err("missing complete minimal failing input".into())
    } else {
        Ok(None)
    }
}

#[cfg(test)]
#[path = "property_tests.rs"]
mod tests;
