use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{
    BOUNDARY_CRATES, EXPECTED_EXCLUDES, EXPECTED_FEATURES, EXPECTED_MEMBERS,
    EXPECTED_PACKAGE_NAMES, FORBIDDEN_FEATURE_NAMES, FORBIDDEN_RUNTIME_FORMAT_DEPENDENCIES,
    FORBIDDEN_UI_DEPENDENCIES, binary_names, expected_set, feature_names, package_name,
    push_set_failure, quoted_array_values, read_manifest, sorted_difference,
};
use super::{shipped_packages, shipped_packages_cases};

fn check_workspace_members(root: &Path, failures: &mut Vec<String>) {
    let cargo_path = root.join("Cargo.toml");
    let manifest = match fs::read_to_string(&cargo_path) {
        Ok(text) => text,
        Err(error) => {
            failures.push(format!("Cargo.toml: unreadable: {error}"));
            return;
        }
    };
    let actual_members = quoted_array_values(&manifest, "members");
    let expected_members = expected_set(EXPECTED_MEMBERS);
    push_set_failure(
        failures,
        "Cargo.toml: workspace.members",
        sorted_difference(&expected_members, &actual_members),
        sorted_difference(&actual_members, &expected_members),
    );

    let actual_excludes = quoted_array_values(&manifest, "exclude");
    let expected_excludes = expected_set(EXPECTED_EXCLUDES);
    push_set_failure(
        failures,
        "Cargo.toml: workspace.exclude",
        sorted_difference(&expected_excludes, &actual_excludes),
        sorted_difference(&actual_excludes, &expected_excludes),
    );
}

fn check_crate_names(root: &Path, failures: &mut Vec<String>) {
    EXPECTED_PACKAGE_NAMES.iter().for_each(|(member_path, expected_name)| {
        if let Some(manifest) = read_manifest(root, member_path, failures) {
            let actual_name = package_name(&manifest);
            if actual_name.as_deref() != Some(*expected_name) {
                failures.push(format!(
                    "{member_path}/Cargo.toml: package.name expected {expected_name:?}, got {actual_name:?}"
                ));
            }
            if *member_path == "crates/velvet_ballistics" {
                let actual_binaries = binary_names(&manifest);
                let expected_binaries = expected_set(&["velvet-ballistics"]);
                push_set_failure(
                    failures,
                    "crates/velvet_ballistics/Cargo.toml: bin names",
                    sorted_difference(&expected_binaries, &actual_binaries),
                    sorted_difference(&actual_binaries, &expected_binaries),
                );
            }
            EXPECTED_FEATURES.iter().for_each(|(feature_path, expected)| {
                if member_path == feature_path {
                    let actual_features = feature_names(&manifest);
                    let expected_features = expected_set(expected);
                    push_set_failure(
                        failures,
                        &format!("{member_path}/Cargo.toml: features"),
                        sorted_difference(&expected_features, &actual_features),
                        sorted_difference(&actual_features, &expected_features),
                    );
                }
            });
            let forbidden_features = feature_names(&manifest)
                .intersection(&expected_set(FORBIDDEN_FEATURE_NAMES))
                .cloned()
                .collect::<Vec<_>>();
            if !forbidden_features.is_empty() {
                failures.push(format!(
                    "{member_path}/Cargo.toml: forbidden feature names {forbidden_features:?}"
                ));
            }
        }
    });
}

/// A user interface crate must not even be a test dependency. A text format crate may be:
/// development and `cfg(kani)` dependencies are not part of a shipped build.
fn check_forbidden_dependencies(root: &Path, failures: &mut Vec<String>) {
    for crate_name in BOUNDARY_CRATES {
        let everything = shipped_packages::with_tests_and_proofs(root, crate_name);
        forbid(
            crate_name,
            "UI",
            everything,
            FORBIDDEN_UI_DEPENDENCIES,
            failures,
        );
        let shipped = shipped_packages::shipped(root, crate_name);
        let formats = FORBIDDEN_RUNTIME_FORMAT_DEPENDENCIES;
        forbid(crate_name, "runtime format", shipped, formats, failures);
    }
}

fn forbid(
    crate_name: &str,
    what: &str,
    packages: Result<BTreeSet<String>, String>,
    forbidden: &[&str],
    failures: &mut Vec<String>,
) {
    let packages = match packages {
        Ok(packages) => packages,
        Err(error) => return failures.push(error),
    };
    let hits = forbidden.iter().filter(|name| packages.contains(**name));
    let hits = hits.collect::<Vec<_>>();
    if !hits.is_empty() {
        failures.push(format!(
            "crates/{crate_name}/Cargo.toml: forbidden {what} dependency in {crate_name}, itself or through another crate: {hits:?}"
        ));
    }
}

/// Every shipped build would hold the Kani dependencies if a cargo configuration set the flag.
fn check_kani_flag(root: &Path, failures: &mut Vec<String>) {
    let members = EXPECTED_MEMBERS.iter().map(|member| root.join(member));
    for directory in std::iter::once(root.to_owned()).chain(members) {
        for name in [".cargo/config.toml", ".cargo/config"] {
            let path = directory.join(name);
            match fs::read_to_string(&path) {
                Ok(text) if shipped_packages::sets_kani(&text) => {
                    failures.push(format!(
                        "{}: sets cfg(kani) for every build",
                        path.display()
                    ));
                }
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    failures.push(format!("{}: unreadable: {error}", path.display()));
                }
                _ => {}
            }
        }
    }
}

fn collect_generated_dirs(root: &Path) -> io::Result<Vec<PathBuf>> {
    let crates_dir = root.join("crates");
    if !crates_dir.exists() {
        return Ok(Vec::new());
    }
    fs::read_dir(crates_dir)?.try_fold(Vec::new(), |mut acc, entry| {
        let path = entry?.path().join("src").join("generated");
        if path.exists() {
            acc.push(path);
        }
        Ok(acc)
    })
}

fn rust_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    fs::read_dir(root)?.try_fold(Vec::new(), |mut acc, entry| {
        let path = entry?.path();
        if path.is_dir() {
            acc.extend(rust_files(&path)?);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            acc.push(path);
        }
        Ok(acc)
    })
}

fn check_generated_boundaries(root: &Path, failures: &mut Vec<String>) {
    match collect_generated_dirs(root) {
        Ok(dirs) => dirs.into_iter().for_each(|dir| match rust_files(&dir) {
            Ok(files) => files
                .into_iter()
                .for_each(|source| match fs::read_to_string(&source) {
                    Ok(text) => FORBIDDEN_UI_DEPENDENCIES
                        .iter()
                        .chain(FORBIDDEN_RUNTIME_FORMAT_DEPENDENCIES.iter())
                        .for_each(|forbidden| {
                            if text.contains(forbidden) {
                                let rel = source
                                    .strip_prefix(root)
                                    .map_or(source.as_path(), |path| path);
                                failures.push(format!(
                                    "{}: forbidden generated boundary token {forbidden}",
                                    rel.display()
                                ));
                            }
                        }),
                    Err(error) => {
                        failures.push(format!("{}: unreadable: {error}", source.display()))
                    }
                }),
            Err(error) => failures.push(format!(
                "{}: unreadable generated dir: {error}",
                dir.display()
            )),
        }),
        Err(error) => failures.push(format!("crates: unreadable: {error}")),
    }
}

pub(crate) fn run() -> i32 {
    let root = match std::env::current_dir() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("InvalidInvocation: cannot read current directory: {error}");
            return 64;
        }
    };
    let mut failures = Vec::new();
    check_kani_flag(&root, &mut failures);
    // The cases below run under the same configuration and would fail for the same reason.
    if failures.is_empty() && !shipped_packages_cases::self_test(&root) {
        return 3;
    }
    check_workspace_members(&root, &mut failures);
    check_crate_names(&root, &mut failures);
    check_forbidden_dependencies(&root, &mut failures);
    check_generated_boundaries(&root, &mut failures);

    failures.iter().for_each(|failure| eprintln!("{failure}"));
    if failures.is_empty() { 0 } else { 1 }
}
