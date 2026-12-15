use super::{
    ARTIFACT_DIR, BUILD_SUBDIR, DocKind, Document, REPRO_DIR, SCHEMA_VERSION, Source, Verdict,
    WORK_DIR, confined, finish,
    fuzz::{build_fuzz, ensure_target, replay_fuzz_binary, tmin_fuzz},
    process::Attempt,
    valid_name, write_repro,
};
use serde_json::{Value, json};
use std::{ffi::OsStr, fs, io::ErrorKind, path::Path};
const MIN_SUFFIX: &str = ".min";
const YAML_SUFFIX: &str = ".yaml";
pub(super) fn shrink_fuzz(
    root: &Path,
    signature: &str,
    target: &str,
    path: &str,
) -> Result<Verdict, String> {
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
    let stage = tempfile::tempdir_in(root.join(REPRO_DIR)).map_err(|err| err.to_string())?;
    let staged = stage.path().join(format!("{name}{MIN_SUFFIX}"));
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
    super::ensure_output_dir(root)?;
    let min = repros.join(format!("{name}{MIN_SUFFIX}"));
    if min.try_exists().map_err(|err| err.to_string())? {
        return Err(format!("refusing to overwrite {}", min.display()));
    }
    Ok(min)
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
    fs::hard_link(staged, min).map_err(|err| format!("{}: {err}", min.display()))?;
    let min_name = format!("{name}{MIN_SUFFIX}");
    let doc = Document {
        kind: DocKind::Repro,
        schema_version: SCHEMA_VERSION,
        source: Source::Fuzz,
        signature: signature.to_owned(),
        package: None,
        target: Some(target.to_owned()),
        test: None,
        artifact: None,
        input: Some(format!("{REPRO_DIR}/{min_name}")),
        run_id: None,
        db: None,
        events: None,
        seed: None,
        case: None,
    };
    match write_repro(root, name, &doc) {
        Ok(repro) => Ok(repro),
        Err(err) => {
            remove_if_exists(min)?;
            Err(err)
        }
    }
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
