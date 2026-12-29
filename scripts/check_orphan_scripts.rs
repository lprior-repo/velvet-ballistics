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
        if extension == Some("sh") && text.contains("--manifest-path") {
            for target in text
                .replace("\\\n", "")
                .lines()
                .filter_map(|line| cargo_script(root, line))
            {
                if files.contains(&target) {
                    named.insert(target);
                }
            }
        }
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

/// Only literal cargo run commands in shell starters, not comments or mentions of a manifest.
fn invocation(line: &str) -> Option<(&Path, Option<&str>)> {
    let words = line
        .split_whitespace()
        .take_while(|word| !word.starts_with('#') && *word != "--")
        .map(|word| word.trim_matches(['\'', '"']))
        .collect::<Vec<_>>();
    let words = words.strip_prefix(&["exec"]).unwrap_or(&words);
    let args = match words {
        ["rustup", "run", _, "cargo", "run", args @ ..] | ["cargo", "run", args @ ..] => args,
        _ => return None,
    };
    let mut manifest = None;
    let mut bin = None;
    let mut args = args.iter().copied();
    while let Some(arg) = args.next() {
        match arg {
            "--manifest-path" if manifest.is_none() => manifest = Some(Path::new(args.next()?)),
            "--bin" if bin.is_none() => bin = Some(args.next()?),
            "--target-dir" | "--profile" | "--target" => {
                args.next()?;
            }
            "--quiet" | "--locked" | "--release" | "--offline" | "--frozen" => (),
            _ => return None,
        }
    }
    Some((manifest?, bin))
}

/// Select a single explicit binary, never a sibling test, library or dependency path.
fn selected_bin<'a>(text: &'a str, selected: Option<&str>) -> Option<&'a str> {
    let mut bins = Vec::new();
    let mut current = None;
    for line in text
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
    {
        if line.starts_with('[') {
            current = if line == "[[bin]]" {
                bins.push((None, None));
                bins.last_mut()
            } else {
                None
            };
            continue;
        }
        let Some((name, path)) = current.as_mut() else {
            continue;
        };
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !matches!(key.trim(), "name" | "path") {
            continue;
        }
        let value = value.trim();
        let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        let value = value.strip_prefix(quote)?.strip_suffix(quote)?;
        match key.trim() {
            "name" => *name = Some(value),
            "path" => *path = Some(value),
            _ => (),
        }
    }
    let mut matching = bins
        .into_iter()
        .filter(|(name, _)| selected.is_none() || *name == selected);
    let (_, path) = matching.next()?;
    matching.next().is_none().then_some(path)?
}

fn cargo_script(root: &Path, line: &str) -> Option<PathBuf> {
    let (manifest, selected) = invocation(line)?;
    if !manifest.starts_with("scripts")
        || !manifest.ends_with("Cargo.toml")
        || manifest
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let local = root.join(manifest).canonicalize().ok()?;
    if !local.starts_with(root.join("scripts")) {
        return None;
    }
    let text = fs::read_to_string(local).ok()?;
    let path = manifest.parent()?.join(selected_bin(&text, selected)?);
    let source = root.join(path).canonicalize().ok()?;
    let relative = source.strip_prefix(root).ok()?;
    relative.starts_with("scripts").then(|| relative.to_owned())
}
