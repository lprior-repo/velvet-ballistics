use std::fs;
use std::path::{Path, PathBuf};

use super::types::*;

pub fn discover_scan_inputs(
    root: RepoRoot,
    config: &ScanConfig,
) -> Result<Vec<ScanInput>, NamingScanError> {
    if !root.0.exists() || !root.0.is_dir() {
        return Err(NamingScanError::InvalidRoot { root });
    }
    let mut inputs = Vec::new();
    collect_inputs(&root.0, &root.0, config, &mut inputs)?;
    inputs.sort_by(|left, right| input_path(left).cmp(input_path(right)));
    Ok(inputs)
}

fn collect_inputs(
    root: &Path,
    current: &Path,
    config: &ScanConfig,
    inputs: &mut Vec<ScanInput>,
) -> Result<(), NamingScanError> {
    let Some(entries) = discover_entries(root, current)? else {
        return Ok(());
    };
    for entry_result in entries {
        let Some(entry) = readable_entry(current, entry_result)? else {
            continue;
        };
        collect_entry(root, config, inputs, entry)?;
    }
    Ok(())
}

fn discover_entries(root: &Path, current: &Path) -> Result<Option<fs::ReadDir>, NamingScanError> {
    match fs::read_dir(current) {
        Ok(entries) => Ok(Some(entries)),
        Err(source) if current != root && discovery_permission_denied(&source) => Ok(None),
        Err(source) => Err(discovery_error(current, source)),
    }
}

fn readable_entry(
    current: &Path,
    entry_result: Result<fs::DirEntry, std::io::Error>,
) -> Result<Option<fs::DirEntry>, NamingScanError> {
    match entry_result {
        Ok(entry) => Ok(Some(entry)),
        Err(source) if discovery_permission_denied(&source) => Ok(None),
        Err(source) => Err(discovery_error(current, source)),
    }
}

fn collect_entry(
    root: &Path,
    config: &ScanConfig,
    inputs: &mut Vec<ScanInput>,
    entry: fs::DirEntry,
) -> Result<(), NamingScanError> {
    let path = entry.path();
    let relative = relative_path(root, &path)?;
    if excluded(&relative, config) {
        return Ok(());
    }
    let Some(file_type) = readable_file_type(&entry, &path)? else {
        return Ok(());
    };
    collect_typed_entry(root, config, inputs, path, relative, file_type)
}

fn readable_file_type(
    entry: &fs::DirEntry,
    path: &Path,
) -> Result<Option<fs::FileType>, NamingScanError> {
    match entry.file_type() {
        Ok(file_type) => Ok(Some(file_type)),
        Err(source) if discovery_permission_denied(&source) => Ok(None),
        Err(source) => Err(discovery_error(path, source)),
    }
}

fn collect_typed_entry(
    root: &Path,
    config: &ScanConfig,
    inputs: &mut Vec<ScanInput>,
    path: PathBuf,
    relative: String,
    file_type: fs::FileType,
) -> Result<(), NamingScanError> {
    if file_type.is_dir() {
        if directory_unreadable_by_permission_bits(&path)? {
            return Ok(());
        }
        collect_inputs(root, &path, config, inputs)
    } else {
        push_eligible_file(inputs, path, &relative);
        Ok(())
    }
}

fn push_eligible_file(inputs: &mut Vec<ScanInput>, path: PathBuf, relative: &str) {
    if eligible(relative) {
        inputs.push(ScanInput::File {
            path: RepoPath::new(relative),
            absolute_path: path,
        });
    }
}

#[cfg(unix)]
fn directory_unreadable_by_permission_bits(path: &Path) -> Result<bool, NamingScanError> {
    use std::os::unix::fs::PermissionsExt;
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.permissions().mode() & 0o444 == 0),
        Err(source) if discovery_permission_denied(&source) => Ok(true),
        Err(source) => Err(discovery_error(path, source)),
    }
}

#[cfg(not(unix))]
fn directory_unreadable_by_permission_bits(_path: &Path) -> Result<bool, NamingScanError> {
    Ok(false)
}

fn discovery_permission_denied(source: &std::io::Error) -> bool {
    source.kind() == std::io::ErrorKind::PermissionDenied
}

fn relative_path(root: &Path, path: &Path) -> Result<String, NamingScanError> {
    path.strip_prefix(root)
        .map(|relative| relative.to_string_lossy().to_string())
        .map_err(|source| NamingScanError::FileDiscoveryFailed {
            path: RepoPath::new(&path.to_string_lossy()),
            source: source.to_string(),
        })
}

fn discovery_error(path: &Path, source: std::io::Error) -> NamingScanError {
    NamingScanError::FileDiscoveryFailed {
        path: RepoPath::new(&path.to_string_lossy()),
        source: source.to_string(),
    }
}

fn excluded(path: &str, config: &ScanConfig) -> bool {
    path.starts_with(".git/")
        || path.starts_with("target/")
        || path.starts_with(".beads/backup/")
        || path.starts_with(".beads/export-state/")
        || config
            .excluded_path_rules
            .iter()
            .any(|rule| path_matches_rule(path, rule))
}

fn path_matches_rule(path: &str, rule: &str) -> bool {
    match rule.strip_suffix("/**") {
        Some(prefix) => prefix_component_matches(path, prefix),
        None => path == rule,
    }
}

fn prefix_component_matches(path: &str, prefix: &str) -> bool {
    let mut path_components = Path::new(path).components();
    Path::new(prefix)
        .components()
        .all(|prefix_component| path_components.next() == Some(prefix_component))
}

fn eligible(path: &str) -> bool {
    path.ends_with(".rs")
        || path.ends_with(".md")
        || path.ends_with(".toml")
        || path.ends_with(".yml")
        || path.ends_with(".yaml")
        || path.ends_with(".sh")
        || path == "Cargo.toml"
}

fn input_path(input: &ScanInput) -> &RepoPath {
    match input {
        ScanInput::Text { path, .. }
        | ScanInput::Bytes { path, .. }
        | ScanInput::File { path, .. } => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config(rules: Vec<String>) -> ScanConfig {
        ScanConfig {
            canonical_table: CanonicalSpellingTable {
                product: CANONICAL_HYPHEN.to_owned(),
                binary: CANONICAL_HYPHEN.to_owned(),
                package: CANONICAL_HYPHEN.to_owned(),
                bead_rig: CANONICAL_HYPHEN.to_owned(),
                crate_module: CANONICAL_UNDERSCORE.to_owned(),
                bead_database: CANONICAL_UNDERSCORE.to_owned(),
                language_version: CANONICAL_LANGUAGE_VERSION.to_owned(),
            },
            allowlist_policy: AllowlistPolicy::Exact(vec![]),
            scan_patterns: vec![],
            excluded_path_rules: rules,
            config_fingerprint: "vb-221".to_owned(),
            report_destination: None,
        }
    }

    fn write_fixture_file(
        root: &Path,
        relative: &str,
        contents: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, contents)?;
        Ok(())
    }

    fn file_input(root: &Path, relative: &str) -> ScanInput {
        ScanInput::File {
            path: RepoPath::new(relative),
            absolute_path: root.join(relative),
        }
    }

    #[test]
    fn discover_scan_inputs_keeps_directory_whose_name_extends_excluded_rule_prefix()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        write_fixture_file(temp.path(), "docs/note.md", "hidden\n")?;
        write_fixture_file(temp.path(), "docs/sub/deep.md", "hidden\n")?;
        write_fixture_file(temp.path(), "docs-old/note.md", "visible\n")?;
        let root = RepoRoot::new(temp.path().to_path_buf());
        let config = test_config(vec!["docs/**".to_owned()]);
        let expected = vec![file_input(temp.path(), "docs-old/note.md")];

        let result = discover_scan_inputs(root, &config);

        check_assert_eq!(result, Ok(expected));
        Ok(())
    }

    #[test]
    fn discover_scan_inputs_excludes_exact_rule_and_rule_with_wildcard_suffix()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        write_fixture_file(temp.path(), "notes/exact.md", "hidden\n")?;
        write_fixture_file(temp.path(), "notes/nested/deep.md", "hidden\n")?;
        write_fixture_file(temp.path(), "notes-old/exact.md", "visible\n")?;
        let root = RepoRoot::new(temp.path().to_path_buf());
        let config = test_config(vec![
            "notes/exact.md".to_owned(),
            "notes/nested/**".to_owned(),
        ]);
        let expected = vec![file_input(temp.path(), "notes-old/exact.md")];

        let result = discover_scan_inputs(root, &config);

        check_assert_eq!(result, Ok(expected));
        Ok(())
    }

    #[test]
    fn generated_exclusions_preserve_similar_components() -> Result<(), Box<dyn std::error::Error>>
    {
        let temp = tempfile::tempdir()?;
        let mut rules = Vec::new();
        let mut expected = Vec::new();
        for name in ["docs", "docs.v1", "資料", "two words"] {
            rules.push(format!("{name}/api/**"));
            write_fixture_file(temp.path(), &format!("{name}/api/deep/page.md"), "hidden")?;
            for suffix in ["-old", "2", "_", ".bak", "β"] {
                for path in [
                    format!("{name}{suffix}/api/page.md"),
                    format!("{name}/api{suffix}/page.md"),
                ] {
                    write_fixture_file(temp.path(), &path, "visible")?;
                    expected.push(file_input(temp.path(), &path));
                }
            }
        }
        expected.sort_by_key(|file| input_path(file).clone());
        let root = RepoRoot::new(temp.path().to_path_buf());
        check_assert_eq!(
            discover_scan_inputs(root, &test_config(rules)),
            Ok(expected)
        );
        Ok(())
    }
}
