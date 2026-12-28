//! Which programs below `scripts` something starts.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Where the programs are started that `scripts` holds.
const STARTERS: &[&str] = &["scripts", ".moon", "crates"];

/// The Rust files of `scripts` that a shell script, a moon task or a test names.
pub(crate) fn started(root: &Path, files: &BTreeSet<PathBuf>) -> Result<BTreeSet<PathBuf>, String> {
    let mut open = files
        .iter()
        .filter(|file| file.starts_with("scripts"))
        .collect::<Vec<_>>();
    let mut named = BTreeSet::new();
    let mut pending = STARTERS
        .iter()
        .map(|name| root.join(name))
        .collect::<Vec<_>>();
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            pending.extend(entries.map(|entry| entry.path()));
            continue;
        }
        let extension = path.extension().and_then(|extension| extension.to_str());
        let starts = matches!(extension, Some("sh" | "yml"))
            || extension == Some("rs") && !path.starts_with(root.join("scripts"));
        if open.is_empty() || !starts {
            continue;
        }
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        open.retain(|file| {
            let name = file.file_name().and_then(|name| name.to_str());
            let found = name.is_some_and(|name| text.contains(&format!("/{name}")));
            if found {
                named.insert(file.to_path_buf());
            }
            !found
        });
    }
    Ok(named)
}
