//! Finds Rust files that no build reads: tests in such a file never run and never fail.
mod cargo_manifest;
mod check_orphan_scripts;
mod check_orphan_sources_cases;
mod check_test_ownership;
mod gate_fixture;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Directories of files that tests or tools read as data. Below `src` there are none.
const DATA: &[&str] = &["/fixtures/", "/ui/", "/ui_snapshots/"];
/// A source file with such an ending is switched off.
const RENAMED: &[&str] = &["pending", "disabled", "skip", "off", "bak", "orig"];
const ALLOW: &str = "scripts/orphan-sources.allow";
const PACKAGES: &str = "crates";
const OUTSIDE: &[&str] = &[
    "fuzz",
    "verification",
    "contracts",
    "kani",
    "scripts",
    "local",
    ROOT_TESTS,
];
/// The workspace root is no package, so cargo builds nothing here.
const ROOT_TESTS: &str = "tests";
const SKIPPED: &[&str] = &["target", ".git", ".beads", "node_modules"];

/// Tracked files that nothing reaches, relative to `root`.
fn orphans(root: &Path) -> Result<Vec<String>, String> {
    let mut files = BTreeSet::new();
    for directory in std::iter::once(&PACKAGES).chain(OUTSIDE) {
        collect(root, Path::new(directory), &mut files)?;
    }
    let packages = packages(&files, root)?;
    let named = check_orphan_scripts::started(root, &files)?;
    let mut pending = VecDeque::new();
    for file in &files {
        let is_package_file = packages.keys().any(|package| file.starts_with(package));
        let started = if file.starts_with("scripts") {
            named.contains(file)
        } else {
            !is_package_file && !file.starts_with(ROOT_TESTS)
        };
        if started || is_target(file, &packages) {
            pending.push_back(file.clone());
        }
    }
    if files
        .iter()
        .filter(|file| file.starts_with(PACKAGES))
        .count()
        == 0
    {
        return Err("no Rust source found below crates".to_owned());
    }
    let mut reached = BTreeSet::new();
    while let Some(file) = pending.pop_front() {
        if reached.insert(file.clone()) {
            pending.extend(
                children(root, &file)?
                    .into_iter()
                    .filter(|child| files.contains(child)),
            );
        }
    }
    let lost = files.difference(&reached).filter_map(|file| file.to_str());
    let never = never_compiled(root, &files)?;
    let is_data = |file: &&str| {
        let place = DATA.iter().find_map(|part| Some((part, file.find(part)?)));
        place.is_some_and(|(part, at)| {
            let below_source = file.get(..at).is_some_and(|before| before.contains("/src"));
            !below_source && (*part == "/fixtures/" || !holds_test(root, Path::new(file)))
        })
    };
    Ok(lost
        .filter(|file| !is_data(file))
        .map(str::to_owned)
        .chain(never)
        .collect())
}

/// Files with a condition such as `cfg(any())` that holds in no build.
fn never_compiled(root: &Path, files: &BTreeSet<PathBuf>) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for file in files.iter().filter(|file| !file.starts_with("scripts")) {
        let text = fs::read_to_string(root.join(file))
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let tokens = check_test_ownership::lexer_tokens(&text);
        let never = (0..tokens.len())
            .find_map(|at| check_test_ownership::never_holds(tokens.get(at..).unwrap_or_default()));
        if let Some(condition) = never {
            found.push(format!("{}: {condition} holds in no build", file.display()));
        }
    }
    Ok(found)
}

fn collect(root: &Path, directory: &Path, files: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(root.join(&directory)) else {
            continue;
        };
        for entry in entries {
            let entry = entry.map_err(|error| format!("{}: {error}", directory.display()))?;
            let path = directory.join(entry.file_name());
            let skipped = SKIPPED.iter().any(|name| entry.file_name() == *name);
            if entry.path().is_dir() && !skipped {
                pending.push(path);
            } else if is_source(&path) {
                files.insert(path);
            }
        }
    }
    Ok(())
}

fn is_source(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    extension.is_some_and(|extension| extension == "rs" || RENAMED.contains(&extension))
}

fn holds_test(root: &Path, file: &Path) -> bool {
    let text = fs::read_to_string(root.join(file)).unwrap_or_default();
    let tokens = check_test_ownership::lexer_tokens(&text);
    let test = ["#", "[", "test", "]"];
    (0..tokens.len())
        .any(|at| check_test_ownership::starts_with(tokens.get(at..).unwrap_or_default(), &test))
}

struct Package {
    targets: BTreeSet<PathBuf>,
    /// The directories whose files cargo does not take for targets by itself.
    undiscovered: Vec<&'static str>,
}

/// Each package directory with the target paths its manifest names.
fn packages(files: &BTreeSet<PathBuf>, root: &Path) -> Result<BTreeMap<PathBuf, Package>, String> {
    let directories = files
        .iter()
        .flat_map(|file| file.ancestors().skip(1))
        .collect::<BTreeSet<_>>();
    let mut out = BTreeMap::new();
    for directory in directories {
        let manifest = root.join(directory).join("Cargo.toml");
        if directory.as_os_str().is_empty() || !manifest.is_file() {
            continue;
        }
        let text = fs::read_to_string(&manifest)
            .map_err(|error| format!("{}: {error}", manifest.display()))?;
        let paths = cargo_manifest::target_paths(&text)
            .into_iter()
            .chain(cargo_manifest::default_paths(&text));
        out.insert(
            directory.to_path_buf(),
            Package {
                targets: paths.map(|path| normal(&directory.join(path))).collect(),
                undiscovered: cargo_manifest::undiscovered(&text),
            },
        );
    }
    Ok(out)
}

/// A file that Cargo compiles by itself: a named target or one it discovers by place.
fn is_target(file: &Path, packages: &BTreeMap<PathBuf, Package>) -> bool {
    if file.extension().is_none_or(|extension| extension != "rs") {
        return false;
    }
    if packages
        .values()
        .any(|package| package.targets.contains(file))
    {
        return true;
    }
    let owner = packages
        .iter()
        .filter(|(directory, _)| file.starts_with(directory))
        .max_by_key(|(directory, _)| directory.components().count());
    let Some((package, inner)) = owner.and_then(|(directory, package)| {
        Some((package, file.strip_prefix(directory).ok()?.to_str()?))
    }) else {
        return false;
    };
    if package
        .undiscovered
        .iter()
        .any(|place| Path::new(inner).starts_with(place))
    {
        return false;
    }
    let parts = inner.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        ["build.rs"] | ["src", "lib.rs" | "main.rs"] => true,
        ["src", "bin", _] | ["src", "bin", _, "main.rs"] => true,
        ["tests" | "benches" | "examples", _]
        | ["tests" | "benches" | "examples", _, "main.rs"] => true,
        _ => false,
    }
}

fn children(root: &Path, file: &Path) -> Result<Vec<PathBuf>, String> {
    let text = fs::read_to_string(root.join(file))
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let edges = check_test_ownership::all_edges(&text);
    let found = edges.iter().filter_map(|edge| {
        let mut candidates = edge.candidates(file).into_iter().map(|path| normal(&path));
        let child = candidates.find(|path| root.join(path).is_file())?;
        let never_tested = check_test_ownership::not_in_tests(&text, edge.offset);
        (!never_tested || !holds_test(root, &child)).then_some(child)
    });
    Ok(found.collect())
}

/// The path without `.` and `..`, which the edges of included files contain.
fn normal(path: &Path) -> PathBuf {
    path.components().fold(PathBuf::new(), |mut out, part| {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(part),
        }
        out
    })
}

/// Orphans without a row, and rows without an orphan. A row is `path|reason`.
fn unexplained(orphans: Vec<String>, allowed: &str) -> Result<Vec<String>, String> {
    let mut reasons = BTreeSet::new();
    for row in allowed
        .lines()
        .filter(|row| !row.is_empty() && !row.starts_with('#'))
    {
        match row.split_once('|') {
            Some((path, reason)) if !reason.trim().is_empty() => reasons.insert(path.to_owned()),
            _ => return Err(format!("{ALLOW}: a row needs a path and a reason: {row}")),
        };
    }
    let found = orphans.iter().cloned().collect::<BTreeSet<_>>();
    let unused = reasons
        .difference(&found)
        .map(|path| format!("{path} is not an orphan any more"));
    let unused = unused.collect::<Vec<_>>();
    Ok(orphans
        .into_iter()
        .filter(|path| !reasons.contains(path))
        .chain(unused)
        .collect())
}

fn main() -> Result<(), String> {
    if !check_orphan_sources_cases::run() {
        return Err("self-test failed".to_owned());
    }
    println!("OrphanSourcesSelfTest: PASS");
    let allowed = fs::read_to_string(ALLOW).map_err(|error| format!("{ALLOW}: {error}"))?;
    let all = orphans(Path::new("."))?;
    let total = all.len();
    let found = unexplained(all, &allowed)?;
    found
        .iter()
        .for_each(|file| println!("OrphanSource|{file}"));
    println!("ScanSummary|orphans={total}|unexplained={}", found.len());
    if found.is_empty() {
        return Ok(());
    }
    eprintln!("No build reads these files. Declare them as a module or a target, or delete them.");
    std::process::exit(2);
}
