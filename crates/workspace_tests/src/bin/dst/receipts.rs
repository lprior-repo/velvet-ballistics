//! Verify collected stdout and process statuses against independently supplied
//! release inputs. See docs/deterministic-simulation.md for the directory layout.
use super::{number, seedplan};
#[cfg(test)]
mod tests;
mod transcript;

use seedplan::{Plan, Stream};
use std::{fs, io::Read, path::Path};

type Check<T> = Result<T, String>;

fn read(path: &Path, limit: u64) -> Check<String> {
    let bad = |e| format!("{}: {e}", path.display());
    if !path.symlink_metadata().map_err(bad)?.is_file() {
        return Err(format!("expected a file at {}", path.display()));
    }
    let mut text = String::new();
    fs::File::open(path)
        .map_err(bad)?
        .take(limit.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(bad)?;
    if !u64::try_from(text.len()).is_ok_and(|size| size <= limit) {
        return Err(format!("oversize file {}", path.display()));
    }
    Ok(text)
}

fn check_revision(revision: &str) -> Check<()> {
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("expected a full lowercase Git revision".into());
    }
    Ok(())
}

fn check_directory(dir: &Path, active: u64) -> Check<()> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
            return Err("expected regular files in the campaign directory".into());
        }
        let name = entry.file_name();
        let name = name.to_str().ok_or("non-UTF8 filename")?;
        if matches!(name, "plan.json" | "revision") {
            continue;
        }
        if let Some((id, "status" | "stdout" | "stderr")) = name.split_once('.')
            && number(id)? < active
        {
            continue;
        }
        return Err(format!("unexpected campaign file {name}"));
    }
    Ok(())
}

fn stream_assignment(stream: &Stream, index: usize) -> Option<(u64, u64)> {
    stream.shards.get(index).map(|s| (s.seed, s.count))
}

fn worker(dir: &Path, revision: &str, plan: &Plan, id: u64) -> Check<()> {
    if read(&dir.join(format!("{id}.status")), 16)? != "0\n" {
        return Err("worker did not exit successfully".into());
    }
    let output = read(&dir.join(format!("{id}.stdout")), 256 * 1024)?;
    let index = usize::try_from(id).map_err(|e| e.to_string())?;
    transcript::verify(
        &output,
        revision,
        id,
        stream_assignment(&plan.runtime, index),
        stream_assignment(&plan.workflow, index),
    )
}

pub(super) fn verify(dir: &Path, revision: &str, plan: &Plan) -> Check<()> {
    check_revision(revision)?;
    let active = plan
        .workers
        .min(plan.runtime.count.max(plan.workflow.count));
    if active == 0 {
        return Err("no seeds assigned".into());
    }
    check_directory(dir, active)?;
    if read(&dir.join("revision"), 64)? != format!("{revision}\n") {
        return Err("revision mismatch".into());
    }
    let manifest = format!("{}\n", plan.to_json()?);
    let limit = u64::try_from(manifest.len()).map_err(|e| e.to_string())?;
    if read(&dir.join("plan.json"), limit)? != manifest {
        return Err("plan differs from requested campaign".into());
    }
    for id in 0..active {
        worker(dir, revision, plan, id).map_err(|e| format!("worker {id}: {e}"))?;
    }
    Ok(())
}
